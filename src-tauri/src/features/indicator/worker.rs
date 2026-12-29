//! 后台 worker：按 tick 驱动悬浮窗显隐、定位与托盘态同步。

use std::sync::atomic::Ordering;
use std::time::Instant;

use crate::cores::config;

use super::notice::{
    active_notice_enabled, clear_notice, expire_notice_if_due, promote_pending_quick_notice,
};
use super::overlay::{
    close_overlay, create_overlay, hide_overlay, overlay_supported, place_overlay, show_overlay,
};
use super::state::{
    DISPLAY_ACTIVITY, OVERLAY_AVAILABLE, OVERLAY_READY, RAW_ACTIVITY, SEED_ONCE, SERVICE_ACTIVE,
    WORKER_STARTED,
};
use super::types::IndicatorActivity;
use super::{HIDE_GRACE, MIN_SHOW, READY_TIMEOUT, WORKER_TICK};

pub fn init(app: &tauri::AppHandle) {
    if WORKER_STARTED.set(()).is_err() {
        return;
    }
    SEED_ONCE.get_or_init(|| {
        crate::cores::config::seed_indicator_cache(app);
    });
    let handle = app.clone();
    std::thread::spawn(move || worker_loop(&handle));
}

/// worker 本地状态：window 由本线程独占，其余字段记录展示时序与托盘态
#[allow(clippy::struct_excessive_bools)]
pub struct WorkerState {
    window: Option<tauri::WebviewWindow>,
    presented: bool,
    tray_active: bool,
    create_failed: bool,
    linux_locked: bool,
    last_non_idle: IndicatorActivity,
    last_active_at: Instant,
    shown_at: Option<Instant>,
    pending_show_since: Option<Instant>,
    target: Option<(i32, i32)>,
}

impl WorkerState {
    fn new() -> Self {
        Self {
            window: None,
            presented: false,
            tray_active: false,
            create_failed: false,
            linux_locked: false,
            last_non_idle: IndicatorActivity::Idle,
            last_active_at: Instant::now(),
            shown_at: None,
            pending_show_since: None,
            target: None,
        }
    }

    /// 清空当前会话的展示状态（窗口销毁或活动结束时）
    fn clear_session(&mut self) {
        clear_notice();
        self.presented = false;
        self.last_non_idle = IndicatorActivity::Idle;
        self.shown_at = None;
        self.pending_show_since = None;
        self.target = None;
    }
}

/// 按两个独立开关过滤原始活动：录音/识别/执行跟随录音浮窗开关，通知跟随收录提醒开关
pub const fn effective_activity(
    raw: IndicatorActivity,
    recording_enabled: bool,
    notice_enabled: bool,
) -> IndicatorActivity {
    match raw {
        IndicatorActivity::Recording
        | IndicatorActivity::Recognizing
        | IndicatorActivity::ExecutingDirective
            if recording_enabled =>
        {
            raw
        }
        IndicatorActivity::Notice if notice_enabled => raw,
        _ => IndicatorActivity::Idle,
    }
}

/// 是否为需要点亮托盘录制态的活动（通知不切换托盘录制态）
pub const fn is_recording_activity(activity: IndicatorActivity) -> bool {
    matches!(
        activity,
        IndicatorActivity::Recording
            | IndicatorActivity::Recognizing
            | IndicatorActivity::ExecutingDirective
    )
}

/// 隐藏宽限期只覆盖录音→识别的短暂空档；执行态与通知结束时不再额外停留
pub const fn hide_grace_applies(display: IndicatorActivity) -> bool {
    matches!(
        display,
        IndicatorActivity::Recording | IndicatorActivity::Recognizing
    )
}

/// 待显示快捷收录通知的补发时机：原始状态空闲且已离开录音→识别宽限期
pub fn pending_notice_can_promote(
    raw: IndicatorActivity,
    last_non_idle: IndicatorActivity,
    in_hide_grace: bool,
) -> bool {
    raw == IndicatorActivity::Idle && !(hide_grace_applies(last_non_idle) && in_hide_grace)
}

/// 后台 worker：按 50ms tick 驱动窗口显隐、定位与托盘状态
pub fn worker_loop(app: &tauri::AppHandle) {
    let mut state = WorkerState::new();
    loop {
        std::thread::sleep(WORKER_TICK);
        let now = Instant::now();
        expire_notice_if_due(now);
        let raw_now = IndicatorActivity::from_u8(RAW_ACTIVITY.load(Ordering::Relaxed));
        let in_hide_grace = now.duration_since(state.last_active_at) < HIDE_GRACE;
        if pending_notice_can_promote(raw_now, state.last_non_idle, in_hide_grace) {
            promote_pending_quick_notice(now);
        }
        let service_active = SERVICE_ACTIVE.load(Ordering::Relaxed);
        let recording_enabled = config::show_recording_indicator_cached();
        let overlay_enabled = recording_enabled
            || config::show_quick_lexicon_notice_cached()
            || config::show_directive_notice_cached();
        let notice_enabled = active_notice_enabled();
        let raw = IndicatorActivity::from_u8(RAW_ACTIVITY.load(Ordering::Relaxed));
        let effective_raw = effective_activity(raw, recording_enabled, notice_enabled);

        if !service_active {
            teardown_window(app, &mut state);
            set_overlay_available(false);
            DISPLAY_ACTIVITY.store(IndicatorActivity::Idle.as_u8(), Ordering::Relaxed);
            sync_tray(app, &mut state, false);
            continue;
        }

        let supported = overlay_supported();
        if supported && overlay_enabled && state.window.is_none() && !state.create_failed {
            match create_overlay(app) {
                Ok(window) => {
                    state.window = Some(window);
                    state.linux_locked = false;
                    OVERLAY_READY.store(false, Ordering::Relaxed);
                    log::info!("indicator overlay prewarmed");
                }
                Err(err) => {
                    state.create_failed = true;
                    log::warn!("failed to create indicator overlay: {err:#}");
                }
            }
        }

        let overlay_window_ready = supported && overlay_enabled && state.window.is_some();
        set_overlay_available(overlay_window_ready);

        if effective_raw != IndicatorActivity::Idle {
            state.last_active_at = now;
            state.last_non_idle = effective_raw;
        }

        if !overlay_window_ready {
            // 降级平台 / 双开关关闭 / 创建失败：以生效状态供主窗口兜底与诊断使用
            if state.presented {
                hide_window(state.window.as_ref());
                state.clear_session();
            }
            DISPLAY_ACTIVITY.store(effective_raw.as_u8(), Ordering::Relaxed);
            sync_tray(app, &mut state, is_recording_activity(effective_raw));
            continue;
        }

        if effective_raw != IndicatorActivity::Idle {
            DISPLAY_ACTIVITY.store(effective_raw.as_u8(), Ordering::Relaxed);
            if !state.presented {
                if state.pending_show_since.is_none() {
                    state.pending_show_since = Some(now);
                }
                let ready = OVERLAY_READY.load(Ordering::Relaxed)
                    || state
                        .pending_show_since
                        .is_some_and(|since| now.duration_since(since) >= READY_TIMEOUT);
                if ready {
                    show_session(app, &mut state, now);
                }
            }
            // 托盘录制态只跟随录音/识别，不跟随收录提醒
            sync_tray(app, &mut state, is_recording_activity(effective_raw));
            continue;
        }

        // 生效活动空闲
        if state.presented {
            let display = state.last_non_idle;
            DISPLAY_ACTIVITY.store(display.as_u8(), Ordering::Relaxed);
            // 通知按配置时长准时隐藏；宽限期只覆盖录音→识别衔接
            let within_grace = hide_grace_applies(display)
                && now.duration_since(state.last_active_at) < HIDE_GRACE;
            let min_elapsed = state
                .shown_at
                .is_none_or(|shown| now.duration_since(shown) >= MIN_SHOW);
            if !within_grace && min_elapsed {
                hide_window(state.window.as_ref());
                state.clear_session();
                DISPLAY_ACTIVITY.store(IndicatorActivity::Idle.as_u8(), Ordering::Relaxed);
                sync_tray(app, &mut state, false);
            } else {
                sync_tray(app, &mut state, is_recording_activity(display));
            }
        } else {
            state.pending_show_since = None;
            state.target = None;
            state.last_non_idle = IndicatorActivity::Idle;
            DISPLAY_ACTIVITY.store(IndicatorActivity::Idle.as_u8(), Ordering::Relaxed);
            sync_tray(app, &mut state, false);
        }
    }
}

/// 设置悬浮窗可用标记
pub fn set_overlay_available(available: bool) {
    OVERLAY_AVAILABLE.store(available, Ordering::Relaxed);
}

/// 同步托盘录制态（仅在变化时更新）
pub fn sync_tray(app: &tauri::AppHandle, state: &mut WorkerState, active: bool) {
    if state.tray_active == active {
        return;
    }
    state.tray_active = active;
    crate::cores::tray::set_recording_state(app, active);
}

/// 展示当前会话的悬浮窗：计算坐标 → 定位 → 平台显示 → 锁 Linux 尺寸
pub fn show_session(app: &tauri::AppHandle, state: &mut WorkerState, now: Instant) {
    let Some(window) = state.window.as_ref() else {
        return;
    };
    if state.target.is_none() {
        match place_overlay(app, window) {
            Ok(position) => state.target = Some(position),
            Err(err) => {
                log::warn!("failed to place indicator overlay: {err:#}");
                state.target = Some((0, 0));
            }
        }
    }
    if let Err(err) = show_overlay(window) {
        log::warn!("failed to show indicator overlay: {err:#}");
        return;
    }
    state.presented = true;
    state.shown_at = Some(now);
    state.pending_show_since = None;
    #[cfg(target_os = "linux")]
    if !state.linux_locked {
        if let Err(err) = window.set_resizable(false) {
            log::warn!("failed to lock indicator overlay size: {err:#}");
        }
        state.linux_locked = true;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = &mut state.linux_locked;
}

/// 隐藏悬浮窗（失败只记日志）
pub fn hide_window(window: Option<&tauri::WebviewWindow>) {
    let Some(window) = window else {
        return;
    };
    if let Err(err) = hide_overlay(window) {
        log::warn!("failed to hide indicator overlay: {err:#}");
    }
}

/// 停止服务时彻底收尾：隐藏并销毁窗口、清空会话
pub fn teardown_window(app: &tauri::AppHandle, state: &mut WorkerState) {
    let _ = app;
    if let Some(window) = state.window.take() {
        if state.presented {
            hide_window(Some(&window));
        }
        if let Err(err) = close_overlay(&window) {
            log::warn!("failed to destroy indicator overlay: {err:#}");
        }
    }
    state.clear_session();
    state.create_failed = false;
    state.linux_locked = false;
    OVERLAY_READY.store(false, Ordering::Relaxed);
}
