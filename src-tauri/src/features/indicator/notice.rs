//! 通知协调器：纯状态转换与全局通知读写。

use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::cores::config;

use super::NOTICE_TEXT_MAX_CHARS;
use super::state::{SERVICE_ACTIVE, current_raw_activity, set_raw_activity};
use super::types::{IndicatorActivity, IndicatorNotice, IndicatorNoticeKind};

/// 短暂通知展示项：类型、文本与过期时间；过期后保留文本直到浮窗完成隐藏
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeEntry {
    pub kind: IndicatorNoticeKind,
    pub text: String,
    pub expires_at: Instant,
}

/// 通知开关快照：纯状态转换只读入参，不直接访问全局配置
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoticeSwitches {
    pub quick_lexicon: bool,
    pub directive: bool,
}

impl NoticeSwitches {
    pub const fn kind_enabled(self, kind: IndicatorNoticeKind) -> bool {
        match kind {
            IndicatorNoticeKind::QuickLexicon => self.quick_lexicon,
            IndicatorNoticeKind::Directive | IndicatorNoticeKind::DirectiveMissed => self.directive,
        }
    }
}

/// 通知状态转换输入快照：当前原始活动、开关、时长与时间输入
#[derive(Debug, Clone, Copy)]
pub struct NoticeContext {
    pub raw_activity: IndicatorActivity,
    pub service_active: bool,
    pub switches: NoticeSwitches,
    pub duration: Duration,
    pub now: Instant,
}

impl NoticeContext {
    pub fn expires_at(self) -> Instant {
        self.now + self.duration
    }
}

/// 通知协调器纯状态：当前通知 + 忙碌期暂存的快捷收录通知
#[derive(Debug, Default, PartialEq, Eq)]
pub struct NoticeCoordinator {
    pub notice: Option<NoticeEntry>,
    pub pending_quick: Option<String>,
}

impl NoticeCoordinator {
    pub const fn new() -> Self {
        Self {
            notice: None,
            pending_quick: None,
        }
    }

    pub fn clear_notice(&mut self) {
        self.notice = None;
    }

    pub fn clear_pending(&mut self) {
        self.pending_quick = None;
    }

    pub fn reset(&mut self) {
        self.clear_notice();
        self.clear_pending();
    }

    /// 当前通知副本：供快照读取
    pub fn display_notice(&self) -> Option<IndicatorNotice> {
        self.notice.as_ref().map(|notice| IndicatorNotice {
            kind: notice.kind,
            text: notice.text.clone(),
        })
    }

    /// 当前生效通知是否仍被对应提醒开关允许
    pub fn active_notice_enabled(&self, switches: NoticeSwitches) -> bool {
        self.notice
            .as_ref()
            .is_some_and(|notice| switches.kind_enabled(notice.kind))
    }

    /// 指令执行开始：服务运行且当前空闲 / 通知态时清通知并返回执行态
    pub fn begin_directive(
        &mut self,
        service_active: bool,
        raw: IndicatorActivity,
    ) -> Option<IndicatorActivity> {
        if !service_active || !matches!(raw, IndicatorActivity::Idle | IndicatorActivity::Notice) {
            return None;
        }
        self.notice = None;
        Some(IndicatorActivity::ExecutingDirective)
    }

    /// 显示通知：返回需写入的新原始活动（`None` 表示保持原状）
    pub fn show(
        &mut self,
        kind: IndicatorNoticeKind,
        raw_text: &str,
        ctx: NoticeContext,
    ) -> Option<IndicatorActivity> {
        let text = truncate_notice_text(raw_text);
        let allow_empty = matches!(kind, IndicatorNoticeKind::DirectiveMissed);
        if (!allow_empty && text.is_empty())
            || !ctx.service_active
            || !ctx.switches.kind_enabled(kind)
        {
            return None;
        }
        if matches!(kind, IndicatorNoticeKind::QuickLexicon)
            && matches!(
                ctx.raw_activity,
                IndicatorActivity::Recording
                    | IndicatorActivity::Recognizing
                    | IndicatorActivity::ExecutingDirective
            )
        {
            if !text.is_empty() {
                self.pending_quick = Some(text);
            }
            return None;
        }
        if !notice_source_allowed(ctx.raw_activity, kind) {
            return None;
        }
        // 指令类通知优先：接管通知态并丢弃忙碌期间暂存的快捷收录通知
        if is_directive_notice(kind) || matches!(kind, IndicatorNoticeKind::QuickLexicon) {
            self.clear_pending();
        }
        self.notice = Some(NoticeEntry {
            kind,
            text,
            expires_at: ctx.expires_at(),
        });
        Some(IndicatorActivity::Notice)
    }

    /// 到期或对应提醒开关关闭时结束后台通知态；文本保留到 worker 隐藏会话时再清理
    pub fn expire(&self, ctx: NoticeContext) -> Option<IndicatorActivity> {
        if ctx.raw_activity != IndicatorActivity::Notice {
            return None;
        }
        let should_expire = self.notice.as_ref().is_none_or(|notice| {
            ctx.now >= notice.expires_at || !ctx.switches.kind_enabled(notice.kind)
        });
        should_expire.then_some(IndicatorActivity::Idle)
    }

    /// 补发待显示的快捷收录通知：仅空闲且开关开启时消费暂存，返回 (是否补发, 新活动)
    pub fn promote(&mut self, ctx: NoticeContext) -> (bool, Option<IndicatorActivity>) {
        if ctx.raw_activity != IndicatorActivity::Idle {
            return (false, None);
        }
        if !ctx.service_active || !ctx.switches.quick_lexicon {
            self.clear_pending();
            return (false, None);
        }
        let Some(text) = self.pending_quick.take() else {
            return (false, None);
        };
        if text.is_empty() {
            return (false, None);
        }
        self.notice = Some(NoticeEntry {
            kind: IndicatorNoticeKind::QuickLexicon,
            text,
            expires_at: ctx.expires_at(),
        });
        (true, Some(IndicatorActivity::Notice))
    }
}

/// 通知状态锁：承载当前通知与待显示快捷收录通知；毒化时恢复内部值
pub static NOTICE_STATE: Mutex<NoticeCoordinator> = Mutex::new(NoticeCoordinator::new());

pub fn notice_state() -> std::sync::MutexGuard<'static, NoticeCoordinator> {
    NOTICE_STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 清空通知文案与过期状态
pub fn clear_notice() {
    notice_state().clear_notice();
}

/// 当前通知副本
pub fn current_notice() -> Option<IndicatorNotice> {
    notice_state().display_notice()
}

/// 当前配置开关快照
pub fn current_switches() -> NoticeSwitches {
    NoticeSwitches {
        quick_lexicon: config::show_quick_lexicon_notice_cached(),
        directive: config::show_directive_notice_cached(),
    }
}

/// 提醒展示时长
pub fn notice_duration() -> Duration {
    Duration::from_millis(u64::from(config::quick_lexicon_notice_duration_ms_cached()))
}

/// 按当前原子状态与时间组装纯转换输入
pub fn notice_context(raw: IndicatorActivity, now: Instant) -> NoticeContext {
    NoticeContext {
        raw_activity: raw,
        service_active: SERVICE_ACTIVE.load(Ordering::Relaxed),
        switches: current_switches(),
        duration: notice_duration(),
        now,
    }
}

/// 是否为指令类通知（完成或未命中），用于执行态接管与优先级判断
pub const fn is_directive_notice(kind: IndicatorNoticeKind) -> bool {
    matches!(
        kind,
        IndicatorNoticeKind::Directive | IndicatorNoticeKind::DirectiveMissed
    )
}

/// 当前生效通知是否仍被对应提醒开关允许
pub fn active_notice_enabled() -> bool {
    notice_state().active_notice_enabled(current_switches())
}

/// 截断通知文本：去首尾空白，超长按字符边界截断并追加省略号
pub fn truncate_notice_text(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= NOTICE_TEXT_MAX_CHARS {
        return trimmed.to_owned();
    }
    let mut out: String = trimmed.chars().take(NOTICE_TEXT_MAX_CHARS - 1).collect();
    out.push('…');
    out
}

/// 通知来源是否允许：空闲/通知态任意通知；指令执行态仅允许指令类通知接管
pub const fn notice_source_allowed(raw: IndicatorActivity, kind: IndicatorNoticeKind) -> bool {
    match raw {
        IndicatorActivity::Idle | IndicatorActivity::Notice => true,
        IndicatorActivity::ExecutingDirective => is_directive_notice(kind),
        IndicatorActivity::Recording | IndicatorActivity::Recognizing => false,
    }
}

/// 通用短暂通知：只做取上下文 + 加锁 + 调纯转换 + 写回原子活动
pub fn show_notice(kind: IndicatorNoticeKind, text: &str) {
    let raw = current_raw_activity();
    let ctx = notice_context(raw, Instant::now());
    let mut state = notice_state();
    if let Some(activity) = state.show(kind, text, ctx) {
        set_raw_activity(activity);
    }
}

/// 快捷收录结果通知
pub fn show_quick_lexicon_notice(text: &str) {
    show_notice(IndicatorNoticeKind::QuickLexicon, text);
}

/// 指令执行结果通知
pub fn show_directive_notice(text: &str) {
    show_notice(IndicatorNoticeKind::Directive, text);
}

/// 指令未命中通知：携带实际参与识别的原始文本供浮窗展示
pub fn show_directive_missed_notice(text: &str) {
    show_notice(IndicatorNoticeKind::DirectiveMissed, text);
}

/// 将待显示的快捷收录通知转为正常通知：仅在空闲且已离开录音→识别宽限期时调用
pub fn promote_pending_quick_notice(now: Instant) -> bool {
    let raw = current_raw_activity();
    let ctx = notice_context(raw, now);
    let (promoted, activity) = notice_state().promote(ctx);
    if let Some(activity) = activity {
        set_raw_activity(activity);
    }
    promoted
}

/// 到期或对应提醒开关关闭时结束后台通知态；只读判断后写回原子状态
pub fn expire_notice_if_due(now: Instant) {
    let raw = current_raw_activity();
    let ctx = notice_context(raw, now);
    let action = notice_state().expire(ctx);
    if let Some(activity) = action {
        set_raw_activity(activity);
    }
}
