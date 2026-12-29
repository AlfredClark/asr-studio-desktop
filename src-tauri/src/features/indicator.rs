//! 录制/识别状态指示门面：类型、通知协调、状态原子、悬浮窗适配与 worker 拆为子模块。
#![allow(unused_imports)]

use std::time::Duration;

#[cfg(target_os = "linux")]
mod linux;

mod notice;
mod overlay;
mod state;
mod types;
mod worker;

#[cfg(test)]
mod tests;

/// 悬浮窗标签：窗口状态插件排除、前端路由与窗口创建共用
pub const OVERLAY_LABEL: &str = "indicator";
/// 指示条逻辑尺寸（宽 × 高）
const OVERLAY_WIDTH: i32 = 260;
const OVERLAY_HEIGHT: i32 = 44;
/// worker 轮询间隔
const WORKER_TICK: Duration = Duration::from_millis(50);
/// 最短展示时长：避免极短录音闪现
const MIN_SHOW: Duration = Duration::from_millis(300);
/// 隐藏宽限期：覆盖 `stop_recording` → `transcribe_file` 的短暂空档
const HIDE_GRACE: Duration = Duration::from_millis(350);
/// 首次展示前等待悬浮页就绪的最长时间
const READY_TIMEOUT: Duration = Duration::from_millis(500);
/// 通知正文最大字符数：超出截断并加省略号，避免大文本在快照轮询中反复传输
const NOTICE_TEXT_MAX_CHARS: usize = 120;

pub use notice::{show_directive_missed_notice, show_directive_notice, show_quick_lexicon_notice};
pub use state::{
    RecognizingGuard, begin_directive_execution, begin_recognizing, finish_directive_execution,
    mark_overlay_ready, on_recording_started, on_recording_stopped, on_service_started,
    on_service_stopped, set_level, snapshot,
};
pub use types::{
    IndicatorActivity, IndicatorNotice, IndicatorNoticeKind, IndicatorRecognitionKind,
    IndicatorSnapshot,
};
pub use worker::init;
