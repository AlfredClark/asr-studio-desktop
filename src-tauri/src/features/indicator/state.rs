//! 指示活动原子状态、电平、生命周期钩子与快照。

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use crate::cores::config;

use super::notice::{current_notice, notice_state};
use super::overlay::opaque_surface;
use super::types::{IndicatorActivity, IndicatorRecognitionKind, IndicatorSnapshot};

pub static RAW_ACTIVITY: AtomicU8 = AtomicU8::new(IndicatorActivity::Idle.as_u8());
pub static DISPLAY_ACTIVITY: AtomicU8 = AtomicU8::new(IndicatorActivity::Idle.as_u8());
pub static LEVEL_BITS: AtomicU32 = AtomicU32::new(0);
pub static RECOGNIZING_KIND: AtomicU8 = AtomicU8::new(IndicatorRecognitionKind::Text.as_u8());
pub static SERVICE_ACTIVE: AtomicBool = AtomicBool::new(false);
pub static OVERLAY_AVAILABLE: AtomicBool = AtomicBool::new(false);
pub static OVERLAY_READY: AtomicBool = AtomicBool::new(false);
pub static WORKER_STARTED: OnceLock<()> = OnceLock::new();

/// 规则化电平：非有限值回落 0，并夹到 0..1
pub const fn normalize_level(level: f32) -> f32 {
    if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// 写入最新音频电平（由录音回调按批更新）
pub fn set_level(level: f32) {
    LEVEL_BITS.store(normalize_level(level).to_bits(), Ordering::Relaxed);
}

/// 读取最新音频电平
pub fn current_level() -> f32 {
    f32::from_bits(LEVEL_BITS.load(Ordering::Relaxed))
}

/// 读取原始活动状态
pub fn current_raw_activity() -> IndicatorActivity {
    IndicatorActivity::from_u8(RAW_ACTIVITY.load(Ordering::Relaxed))
}

/// 写入原始活动状态
pub fn set_raw_activity(activity: IndicatorActivity) {
    RAW_ACTIVITY.store(activity.as_u8(), Ordering::Relaxed);
}

/// 重置活动状态与电平（活动结束/服务停止）
pub fn reset_activity() {
    notice_state().reset();
    set_raw_activity(IndicatorActivity::Idle);
    LEVEL_BITS.store(0, Ordering::Relaxed);
}

/// 指令转写完成后进入执行态：仅在服务运行且当前空闲/通知态时生效，避免覆盖进行中的录音或识别
pub fn begin_directive_execution() {
    let service_active = SERVICE_ACTIVE.load(Ordering::Relaxed);
    let raw = current_raw_activity();
    let mut state = notice_state();
    if let Some(activity) = state.begin_directive(service_active, raw) {
        set_raw_activity(activity);
    }
}

/// 结束执行态：仅在仍为执行态时回到空闲，已进入完成通知时保持不动
pub fn finish_directive_execution() {
    if current_raw_activity() == IndicatorActivity::ExecutingDirective {
        set_raw_activity(IndicatorActivity::Idle);
    }
}

/// 开始录音钩子：进入 `Recording`、清空旧电平与未完成通知
pub fn on_recording_started() {
    notice_state().reset();
    LEVEL_BITS.store(0, Ordering::Relaxed);
    set_raw_activity(IndicatorActivity::Recording);
}

/// 停止录音钩子：仅从 `Recording` 回到 `Idle`（不误清识别态）
pub fn on_recording_stopped() {
    LEVEL_BITS.store(0, Ordering::Relaxed);
    if current_raw_activity() == IndicatorActivity::Recording {
        set_raw_activity(IndicatorActivity::Idle);
    }
}

/// 识别开始：清除未完成通知并进入识别态
pub fn on_recognizing_started(kind: IndicatorRecognitionKind) {
    notice_state().clear_notice();
    RECOGNIZING_KIND.store(kind.as_u8(), Ordering::Relaxed);
    set_raw_activity(IndicatorActivity::Recognizing);
}

/// 识别结束：仅从 `Recognizing` 回到 `Idle`
pub fn on_recognizing_stopped() {
    if current_raw_activity() == IndicatorActivity::Recognizing {
        set_raw_activity(IndicatorActivity::Idle);
    }
}

/// 识别守卫：无论正常返回、取消、超时还是 panic 都在 drop 时恢复空闲
pub struct RecognizingGuard {
    active: bool,
}

impl Drop for RecognizingGuard {
    fn drop(&mut self) {
        if self.active {
            self.active = false;
            on_recognizing_stopped();
        }
    }
}

/// 进入识别态并返回 RAII 守卫；调用方在取得转写排队锁后调用，`kind` 区分文本与指令场景
pub fn begin_recognizing(kind: IndicatorRecognitionKind) -> RecognizingGuard {
    on_recognizing_started(kind);
    RecognizingGuard { active: true }
}

/// 标记服务启动成功：允许预创建悬浮窗
pub fn on_service_started(app: &tauri::AppHandle) {
    SEED_ONCE.get_or_init(|| {
        crate::cores::config::seed_indicator_cache(app);
    });
    SERVICE_ACTIVE.store(true, Ordering::Relaxed);
}

/// 标记服务停止：清空活动状态与电平，worker 下一 tick 清理窗口
pub fn on_service_stopped() {
    SERVICE_ACTIVE.store(false, Ordering::Relaxed);
    reset_activity();
}

/// 启动时从持久化配置写入一次运行时缓存（未启动服务前也正确）
pub static SEED_ONCE: OnceLock<()> = OnceLock::new();

/// 悬浮页完成首次快照与渲染后标记就绪，worker 允许首次显示
pub fn mark_overlay_ready() {
    OVERLAY_READY.store(true, Ordering::Relaxed);
}

/// 读取当前快照（原子状态 + 通知短锁）
pub fn snapshot() -> IndicatorSnapshot {
    let activity = IndicatorActivity::from_u8(DISPLAY_ACTIVITY.load(Ordering::Relaxed));
    IndicatorSnapshot {
        activity,
        level: current_level(),
        overlay_available: OVERLAY_AVAILABLE.load(Ordering::Relaxed),
        opaque: opaque_surface(),
        accent: config::indicator_accent_cached(),
        opacity: config::indicator_opacity_cached(),
        shape: config::indicator_shape_cached(),
        theme: config::indicator_theme_cached(),
        border: config::indicator_border_cached(),
        recognizing_kind: IndicatorRecognitionKind::from_u8(
            RECOGNIZING_KIND.load(Ordering::Relaxed),
        ),
        notice: if activity == IndicatorActivity::Notice {
            current_notice()
        } else {
            None
        },
        enabled: config::show_recording_indicator_cached(),
    }
}
