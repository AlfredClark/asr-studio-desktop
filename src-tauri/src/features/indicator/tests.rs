use super::notice::*;
use super::overlay::*;
use super::state::*;
use super::types::*;
use super::worker::*;
use super::*;
use crate::cores::config::IndicatorPosition;
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

static STATE_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn activity_roundtrips_through_u8() {
    for activity in [
        IndicatorActivity::Idle,
        IndicatorActivity::Recording,
        IndicatorActivity::Recognizing,
        IndicatorActivity::ExecutingDirective,
        IndicatorActivity::Notice,
    ] {
        assert_eq!(IndicatorActivity::from_u8(activity.as_u8()), activity);
    }
    assert_eq!(
        IndicatorActivity::from_u8(99),
        IndicatorActivity::Idle,
        "未知值回落空闲"
    );
}

#[test]
fn effective_activity_respects_independent_switches() {
    assert_eq!(
        effective_activity(IndicatorActivity::Recording, false, true),
        IndicatorActivity::Idle
    );
    assert_eq!(
        effective_activity(IndicatorActivity::Recognizing, false, true),
        IndicatorActivity::Idle
    );
    assert_eq!(
        effective_activity(IndicatorActivity::Notice, true, false),
        IndicatorActivity::Idle
    );
    assert_eq!(
        effective_activity(IndicatorActivity::Notice, false, true),
        IndicatorActivity::Notice
    );
    assert_eq!(
        effective_activity(IndicatorActivity::Recording, true, false),
        IndicatorActivity::Recording
    );
    assert_eq!(
        effective_activity(IndicatorActivity::Notice, true, true),
        IndicatorActivity::Notice
    );
    // 执行态跟随录音浮窗开关，通知开关不决定其显隐
    assert_eq!(
        effective_activity(IndicatorActivity::ExecutingDirective, true, false),
        IndicatorActivity::ExecutingDirective
    );
    assert_eq!(
        effective_activity(IndicatorActivity::ExecutingDirective, false, true),
        IndicatorActivity::Idle
    );
    assert!(is_recording_activity(IndicatorActivity::Recording));
    assert!(is_recording_activity(IndicatorActivity::Recognizing));
    assert!(is_recording_activity(IndicatorActivity::ExecutingDirective));
    assert!(!is_recording_activity(IndicatorActivity::Notice));
}

#[test]
fn notice_source_allows_only_directive_notice_from_execution() {
    assert!(notice_source_allowed(
        IndicatorActivity::Idle,
        IndicatorNoticeKind::QuickLexicon
    ));
    assert!(notice_source_allowed(
        IndicatorActivity::Notice,
        IndicatorNoticeKind::Directive
    ));
    assert!(notice_source_allowed(
        IndicatorActivity::ExecutingDirective,
        IndicatorNoticeKind::Directive
    ));
    assert!(notice_source_allowed(
        IndicatorActivity::ExecutingDirective,
        IndicatorNoticeKind::DirectiveMissed
    ));
    assert!(!notice_source_allowed(
        IndicatorActivity::ExecutingDirective,
        IndicatorNoticeKind::QuickLexicon
    ));
    assert!(!notice_source_allowed(
        IndicatorActivity::Recording,
        IndicatorNoticeKind::Directive
    ));
    assert!(!notice_source_allowed(
        IndicatorActivity::Recognizing,
        IndicatorNoticeKind::QuickLexicon
    ));
}

#[test]
fn hide_grace_only_covers_recording_and_recognizing() {
    assert!(hide_grace_applies(IndicatorActivity::Recording));
    assert!(hide_grace_applies(IndicatorActivity::Recognizing));
    assert!(!hide_grace_applies(IndicatorActivity::ExecutingDirective));
    assert!(!hide_grace_applies(IndicatorActivity::Notice));
    assert!(!hide_grace_applies(IndicatorActivity::Idle));
}

fn test_switches(quick: bool, directive: bool) -> NoticeSwitches {
    NoticeSwitches {
        quick_lexicon: quick,
        directive,
    }
}

fn test_context(raw: IndicatorActivity) -> NoticeContext {
    NoticeContext {
        raw_activity: raw,
        service_active: true,
        switches: test_switches(true, true),
        duration: Duration::from_secs(2),
        now: Instant::now(),
    }
}

#[test]
fn pending_quick_notice_waits_for_busy_cycle_and_grace() {
    // 表驱动：空闲可补发；录音/识别/执行中不补发；宽限期内不提前冒出
    let cases = [
        (
            IndicatorActivity::Idle,
            IndicatorActivity::Idle,
            false,
            true,
        ),
        (
            IndicatorActivity::Recording,
            IndicatorActivity::Recording,
            false,
            false,
        ),
        (
            IndicatorActivity::Idle,
            IndicatorActivity::Recording,
            true,
            false,
        ),
        (
            IndicatorActivity::Idle,
            IndicatorActivity::Recognizing,
            true,
            false,
        ),
        (
            IndicatorActivity::Idle,
            IndicatorActivity::Recognizing,
            false,
            true,
        ),
        (
            IndicatorActivity::Idle,
            IndicatorActivity::ExecutingDirective,
            false,
            true,
        ),
    ];
    for (raw, last_non_idle, in_grace, expected) in cases {
        assert_eq!(
            pending_notice_can_promote(raw, last_non_idle, in_grace),
            expected,
            "raw={raw:?} last={last_non_idle:?} grace={in_grace}"
        );
    }
}

#[test]
fn notice_coordinator_stages_quick_notice_while_busy() {
    let cases = [
        IndicatorActivity::Recording,
        IndicatorActivity::Recognizing,
        IndicatorActivity::ExecutingDirective,
    ];
    for raw in cases {
        let mut coordinator = NoticeCoordinator::new();
        let activity = coordinator.show(
            IndicatorNoticeKind::QuickLexicon,
            " 收录词条 ",
            test_context(raw),
        );
        assert_eq!(activity, None, "raw={raw:?}");
        assert_eq!(coordinator.pending_quick.as_deref(), Some("收录词条"));
        assert!(coordinator.notice.is_none());
    }
}

#[test]
fn notice_coordinator_shows_immediately_when_idle_and_clears_pending() {
    for raw in [IndicatorActivity::Idle, IndicatorActivity::Notice] {
        let mut coordinator = NoticeCoordinator::new();
        coordinator.pending_quick = Some("旧暂存".to_owned());
        let activity = coordinator.show(
            IndicatorNoticeKind::QuickLexicon,
            "新收录",
            test_context(raw),
        );
        assert_eq!(activity, Some(IndicatorActivity::Notice), "raw={raw:?}");
        assert_eq!(coordinator.pending_quick, None);
        let notice = coordinator.notice.as_ref().expect("notice set");
        assert_eq!(notice.kind, IndicatorNoticeKind::QuickLexicon);
        assert_eq!(notice.text, "新收录");
    }
}

#[test]
fn notice_coordinator_directive_notice_clears_pending_and_respects_switch() {
    // 指令通知开启：执行态接管并清空忙碌暂存
    let mut coordinator = NoticeCoordinator::new();
    coordinator.pending_quick = Some("待补发".to_owned());
    let activity = coordinator.show(
        IndicatorNoticeKind::Directive,
        "打开记事本",
        test_context(IndicatorActivity::ExecutingDirective),
    );
    assert_eq!(activity, Some(IndicatorActivity::Notice));
    assert_eq!(coordinator.pending_quick, None);
    assert_eq!(
        coordinator.notice.as_ref().map(|notice| notice.kind),
        Some(IndicatorNoticeKind::Directive)
    );

    // 指令提醒关闭：不覆盖暂存；后续空闲空闲（快捷提醒开启）仍可补发
    let mut coordinator = NoticeCoordinator::new();
    coordinator.show(
        IndicatorNoticeKind::QuickLexicon,
        "待补发",
        test_context(IndicatorActivity::Recording),
    );
    let mut ctx = test_context(IndicatorActivity::ExecutingDirective);
    ctx.switches = test_switches(true, false);
    assert_eq!(
        coordinator.show(IndicatorNoticeKind::Directive, "打开记事本", ctx),
        None
    );
    assert_eq!(coordinator.pending_quick.as_deref(), Some("待补发"));
    assert!(coordinator.notice.is_none());

    let mut promote_ctx = test_context(IndicatorActivity::Idle);
    promote_ctx.now += Duration::from_millis(500);
    let (promoted, activity) = coordinator.promote(promote_ctx);
    assert!(promoted);
    assert_eq!(activity, Some(IndicatorActivity::Notice));
    let notice = coordinator.notice.as_ref().expect("promoted notice");
    assert_eq!(notice.kind, IndicatorNoticeKind::QuickLexicon);
    assert_eq!(notice.text, "待补发");
}

#[test]
fn notice_coordinator_promote_only_on_idle_and_enabled() {
    let base = Instant::now();
    let cases = [
        (
            IndicatorActivity::Recording,
            true,
            true,
            "残留",
            false,
            Some("残留"),
        ),
        (IndicatorActivity::Idle, false, true, "停服", false, None),
        // 快捷收录开关关闭：清空暂存且不补发
        (IndicatorActivity::Idle, true, false, "关闭", false, None),
        (IndicatorActivity::Idle, true, true, "补发", true, None),
    ];
    for (raw, service_active, quick_enabled, text, expected_promoted, expected_pending) in cases {
        let mut coordinator = NoticeCoordinator::new();
        coordinator.pending_quick = Some(text.to_owned());
        let ctx = NoticeContext {
            raw_activity: raw,
            service_active,
            switches: test_switches(quick_enabled, true),
            duration: Duration::from_secs(2),
            now: base,
        };
        let (promoted, activity) = coordinator.promote(ctx);
        assert_eq!(promoted, expected_promoted, "case text={text}");
        assert_eq!(
            activity,
            expected_promoted.then_some(IndicatorActivity::Notice),
            "case text={text}"
        );
        assert_eq!(
            coordinator.pending_quick.as_deref(),
            expected_pending,
            "case text={text}"
        );
    }
}

#[test]
fn notice_coordinator_expire_table() {
    let now = Instant::now();
    let fresh = NoticeEntry {
        kind: IndicatorNoticeKind::QuickLexicon,
        text: "通知".to_owned(),
        expires_at: now + Duration::from_secs(2),
    };
    let expired = NoticeEntry {
        expires_at: now,
        ..fresh.clone()
    };
    let cases = [
        (
            IndicatorActivity::Notice,
            Some(fresh.clone()),
            now,
            test_switches(true, true),
            None,
        ),
        (
            IndicatorActivity::Notice,
            Some(fresh.clone()),
            now + Duration::from_secs(3),
            test_switches(true, true),
            Some(IndicatorActivity::Idle),
        ),
        (
            IndicatorActivity::Notice,
            Some(fresh),
            now,
            test_switches(false, true),
            Some(IndicatorActivity::Idle),
        ),
        (
            IndicatorActivity::Recording,
            Some(expired),
            now + Duration::from_secs(3),
            test_switches(true, true),
            None,
        ),
    ];
    for (raw, notice, at, switches, expected) in cases {
        let coordinator = NoticeCoordinator {
            notice,
            pending_quick: None,
        };
        let ctx = NoticeContext {
            raw_activity: raw,
            service_active: true,
            switches,
            duration: Duration::from_secs(2),
            now: at,
        };
        assert_eq!(coordinator.expire(ctx), expected);
    }
}

#[test]
fn lifecycle_hooks_clear_notice_and_pending() {
    let _guard = STATE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for hook in ["new_recording", "service_stopped"] {
        {
            let mut state = notice_state();
            state.notice = Some(NoticeEntry {
                kind: IndicatorNoticeKind::Directive,
                text: "旧通知".to_owned(),
                expires_at: Instant::now() + Duration::from_secs(2),
            });
            state.pending_quick = Some("待补发".to_owned());
        }
        SERVICE_ACTIVE.store(true, Ordering::Relaxed);
        set_raw_activity(IndicatorActivity::Notice);
        match hook {
            "new_recording" => on_recording_started(),
            _ => on_service_stopped(),
        }
        let state = notice_state();
        assert!(state.notice.is_none(), "hook={hook}");
        assert!(state.pending_quick.is_none(), "hook={hook}");
        drop(state);
        assert_eq!(
            current_raw_activity(),
            if hook == "new_recording" {
                IndicatorActivity::Recording
            } else {
                IndicatorActivity::Idle
            }
        );
    }
    SERVICE_ACTIVE.store(false, Ordering::Relaxed);
    LEVEL_BITS.store(0, Ordering::Relaxed);
}

#[test]
fn directive_missed_notice_kind_uses_directive_family() {
    assert!(is_directive_notice(IndicatorNoticeKind::Directive));
    assert!(is_directive_notice(IndicatorNoticeKind::DirectiveMissed));
    assert!(!is_directive_notice(IndicatorNoticeKind::QuickLexicon));
}

#[test]
fn directive_execution_transitions_finish_without_clearing_notice() {
    let _guard = STATE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    notice_state().reset();
    set_raw_activity(IndicatorActivity::Idle);
    SERVICE_ACTIVE.store(true, Ordering::Relaxed);

    begin_directive_execution();
    assert_eq!(
        IndicatorActivity::from_u8(RAW_ACTIVITY.load(Ordering::Relaxed)),
        IndicatorActivity::ExecutingDirective
    );
    finish_directive_execution();
    assert_eq!(
        IndicatorActivity::from_u8(RAW_ACTIVITY.load(Ordering::Relaxed)),
        IndicatorActivity::Idle
    );

    // 已进入完成通知时 finish 保持不动；空闲时 begin 仍可进入执行态
    set_raw_activity(IndicatorActivity::Notice);
    finish_directive_execution();
    assert_eq!(
        IndicatorActivity::from_u8(RAW_ACTIVITY.load(Ordering::Relaxed)),
        IndicatorActivity::Notice
    );
    set_raw_activity(IndicatorActivity::Idle);
    begin_directive_execution();
    assert_eq!(
        IndicatorActivity::from_u8(RAW_ACTIVITY.load(Ordering::Relaxed)),
        IndicatorActivity::ExecutingDirective
    );

    set_raw_activity(IndicatorActivity::Idle);
    notice_state().reset();
    SERVICE_ACTIVE.store(false, Ordering::Relaxed);
}

#[test]
fn notice_text_truncates_on_char_boundary() {
    assert_eq!(truncate_notice_text("  已收录：成长  "), "已收录：成长");
    let exact = "字".repeat(NOTICE_TEXT_MAX_CHARS);
    assert_eq!(truncate_notice_text(&exact), exact);
    let long = "字".repeat(NOTICE_TEXT_MAX_CHARS + 12);
    let clamped = truncate_notice_text(&long);
    assert_eq!(clamped.chars().count(), NOTICE_TEXT_MAX_CHARS);
    assert!(clamped.ends_with('…'));
}

#[test]
fn notice_kind_roundtrips_through_snake_case() {
    for (kind, expected) in [
        (IndicatorNoticeKind::QuickLexicon, "quick_lexicon"),
        (IndicatorNoticeKind::Directive, "directive"),
        (IndicatorNoticeKind::DirectiveMissed, "directive_missed"),
    ] {
        let raw = serde_json::to_value(kind).expect("notice kind serializes");
        assert_eq!(raw, serde_json::json!(expected));
        let back: IndicatorNoticeKind =
            serde_json::from_value(raw).expect("notice kind deserializes");
        assert_eq!(back, kind);
    }
}

#[test]
fn recognition_kind_roundtrips_through_u8() {
    for kind in [
        IndicatorRecognitionKind::Text,
        IndicatorRecognitionKind::Directive,
    ] {
        assert_eq!(IndicatorRecognitionKind::from_u8(kind.as_u8()), kind);
    }
    assert_eq!(
        IndicatorRecognitionKind::from_u8(99),
        IndicatorRecognitionKind::Text,
        "未知值回落文本识别"
    );
}

#[test]
fn level_normalizes_to_unit_range_or_zero() {
    assert_eq!(normalize_level(-1.0), 0.0);
    assert_eq!(normalize_level(2.0), 1.0);
    assert_eq!(normalize_level(0.25), 0.25);
    assert_eq!(normalize_level(f32::NAN), 0.0);
    assert_eq!(normalize_level(f32::INFINITY), 0.0);
}

#[test]
fn compute_position_centers_on_work_area_with_bottom_margin() {
    let work = WorkRect {
        x: 0,
        y: 25,
        width: 1280,
        height: 706,
    };
    assert_eq!(
        compute_position(work, (260, 44), 1.0, IndicatorPosition::Bottom, 56),
        (510, 631)
    );
}

#[test]
fn compute_position_places_on_top_with_configured_margin() {
    let work = WorkRect {
        x: 0,
        y: 25,
        width: 1280,
        height: 706,
    };
    assert_eq!(
        compute_position(work, (260, 44), 1.0, IndicatorPosition::Top, 16),
        (510, 41)
    );
    assert_eq!(
        compute_position(work, (260, 44), 1.0, IndicatorPosition::Top, 256),
        (510, 281)
    );
}

#[test]
fn compute_position_handles_negative_origin_and_scale() {
    let work = WorkRect {
        x: -1920,
        y: 0,
        width: 1920,
        height: 1040,
    };
    assert_eq!(
        compute_position(work, (520, 88), 2.0, IndicatorPosition::Bottom, 56),
        (-1220, 840)
    );
    assert_eq!(
        compute_position(work, (520, 88), 2.0, IndicatorPosition::Top, 56),
        (-1220, 112)
    );
}
