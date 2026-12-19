//! 录制/识别状态指示：维护活动状态、实时音频电平与悬浮窗生命周期。
//!
//! 后端是活动状态的唯一来源：`audio` 与 `asr` 在生命周期节点调用本模块的钩子，
//! 前端通过只读快照命令轮询展示，避免新增 capabilities / Tauri 事件契约。
//! 悬浮窗由后台 worker 统一管理：支持平台预创建并显示；Linux Wayland 在合成器支持
//! layer-shell 且系统库可用时原生显示，否则与移动端一起降级为主窗口内指示与托盘状态；
//! macOS 全屏 Spaces 不显示悬浮窗属已知限制。

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::cores::config::{
    self, IndicatorAccent, IndicatorPosition, IndicatorShape, IndicatorTheme,
};

#[cfg(target_os = "linux")]
mod linux;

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

/// 指示活动状态：落盘/快照使用 `snake_case`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorActivity {
    /// 空闲
    #[default]
    Idle,
    /// 正在录音
    Recording,
    /// 正在识别/转写
    Recognizing,
}

impl IndicatorActivity {
    /// 转为原子存储值
    const fn as_u8(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Recording => 1,
            Self::Recognizing => 2,
        }
    }

    /// 从原子值恢复；未知值回落空闲
    const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Recording,
            2 => Self::Recognizing,
            _ => Self::Idle,
        }
    }
}

/// 识别态展示文案对应的触发场景：普通文本识别或指令匹配
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorRecognitionKind {
    /// 常规语音文本识别（快捷键语音 / 测试转写）
    #[default]
    Text,
    /// 指令触发匹配（原始文本转写）
    Directive,
}

impl IndicatorRecognitionKind {
    /// 转为原子存储值
    const fn as_u8(self) -> u8 {
        match self {
            Self::Text => 0,
            Self::Directive => 1,
        }
    }

    /// 从原子值恢复；未知值回落文本识别
    const fn from_u8(value: u8) -> Self {
        if value == 1 {
            Self::Directive
        } else {
            Self::Text
        }
    }
}

/// 只读快照：供悬浮页与主窗口兜底轮询
// 扁平只读 DTO：多个独立布尔字段直接对应前端样式/能力开关，拆枚举反而增加映射成本
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct IndicatorSnapshot {
    /// 展示态（包含隐藏宽限期的最后活动状态）
    pub activity: IndicatorActivity,
    /// 最新音频电平（0..1）
    pub level: f32,
    /// 当前是否由悬浮窗承担指示
    pub overlay_available: bool,
    /// 悬浮窗样式是否不透明（Linux 无合成器透明回退）
    pub opaque: bool,
    /// 悬浮指示强调色
    pub accent: IndicatorAccent,
    /// 悬浮指示背景不透明度（百分比，25..=100）
    pub opacity: u8,
    /// 悬浮指示圆角形态
    pub shape: IndicatorShape,
    /// 悬浮指示主题（深色 / 浅色 / 跟随系统）
    pub theme: IndicatorTheme,
    /// 悬浮指示是否显示描边
    pub border: bool,
    /// 当前识别态对应场景（文本 / 指令），仅识别态生效
    pub recognizing_kind: IndicatorRecognitionKind,
    /// 录制指示配置开关是否开启
    pub enabled: bool,
}

static RAW_ACTIVITY: AtomicU8 = AtomicU8::new(IndicatorActivity::Idle.as_u8());
static DISPLAY_ACTIVITY: AtomicU8 = AtomicU8::new(IndicatorActivity::Idle.as_u8());
static LEVEL_BITS: AtomicU32 = AtomicU32::new(0);
static RECOGNIZING_KIND: AtomicU8 = AtomicU8::new(IndicatorRecognitionKind::Text.as_u8());
static SERVICE_ACTIVE: AtomicBool = AtomicBool::new(false);
static OVERLAY_AVAILABLE: AtomicBool = AtomicBool::new(false);
static OVERLAY_READY: AtomicBool = AtomicBool::new(false);
static WORKER_STARTED: OnceLock<()> = OnceLock::new();

/// 规则化电平：非有限值回落 0，并夹到 0..1
const fn normalize_level(level: f32) -> f32 {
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
fn current_level() -> f32 {
    f32::from_bits(LEVEL_BITS.load(Ordering::Relaxed))
}

/// 写入原始活动状态
fn set_raw_activity(activity: IndicatorActivity) {
    RAW_ACTIVITY.store(activity.as_u8(), Ordering::Relaxed);
}

/// 重置活动状态与电平（活动结束/服务停止）
fn reset_activity() {
    set_raw_activity(IndicatorActivity::Idle);
    LEVEL_BITS.store(0, Ordering::Relaxed);
}

/// 开始录音钩子：进入 `Recording` 并清空旧电平
pub fn on_recording_started() {
    LEVEL_BITS.store(0, Ordering::Relaxed);
    set_raw_activity(IndicatorActivity::Recording);
}

/// 停止录音钩子：仅从 `Recording` 回到 `Idle`（不误清识别态）
pub fn on_recording_stopped() {
    LEVEL_BITS.store(0, Ordering::Relaxed);
    if IndicatorActivity::from_u8(RAW_ACTIVITY.load(Ordering::Relaxed))
        == IndicatorActivity::Recording
    {
        set_raw_activity(IndicatorActivity::Idle);
    }
}

/// 识别开始
fn on_recognizing_started(kind: IndicatorRecognitionKind) {
    RECOGNIZING_KIND.store(kind.as_u8(), Ordering::Relaxed);
    set_raw_activity(IndicatorActivity::Recognizing);
}

/// 识别结束：仅从 `Recognizing` 回到 `Idle`
fn on_recognizing_stopped() {
    if IndicatorActivity::from_u8(RAW_ACTIVITY.load(Ordering::Relaxed))
        == IndicatorActivity::Recognizing
    {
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
static SEED_ONCE: OnceLock<()> = OnceLock::new();

/// 悬浮页完成首次快照与渲染后标记就绪，worker 允许首次显示
pub fn mark_overlay_ready() {
    OVERLAY_READY.store(true, Ordering::Relaxed);
}

/// 读取当前快照（纯原子读，无锁）
pub fn snapshot() -> IndicatorSnapshot {
    IndicatorSnapshot {
        activity: IndicatorActivity::from_u8(DISPLAY_ACTIVITY.load(Ordering::Relaxed)),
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
        enabled: config::show_recording_indicator_cached(),
    }
}

/// 悬浮窗是否启用透明表面：Windows / macOS 始终透明；Linux 仅 Wayland layer-shell
/// 且未禁用 `WebKitGTK` DMABUF 渲染器时启用 RGBA 透传（圆角胶囊），X11 或禁用 DMABUF 时
/// 回退不透明矩形（禁用 DMABUF 时透明窗口局部重绘会丢失未损伤区域）
fn transparent_surface() -> bool {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        true
    }
    #[cfg(target_os = "linux")]
    {
        crate::cores::system::is_wayland_session()
            && !crate::cores::system::is_dmabuf_renderer_disabled()
            && !crate::cores::system::is_webkit_compositing_disabled()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// 悬浮窗是否使用不透明容器：仅 Linux X11 回退为铺满窗口的矩形，其余平台走透明胶囊
fn opaque_surface() -> bool {
    cfg!(target_os = "linux") && !transparent_surface()
}

/// 当前平台是否支持悬浮窗：Windows / macOS / Linux X11 支持；Linux Wayland 在合成器支持
/// layer-shell 且系统库可用时支持，否则降级；移动端不支持
fn overlay_supported() -> bool {
    #[cfg(target_os = "linux")]
    {
        return !crate::cores::system::is_wayland_session() || linux::wayland_available();
    }
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        return true;
    }
    #[allow(unreachable_code)]
    false
}

/// 初始化 indicator：写入配置缓存并启动 worker（幂等）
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

/// 工作区矩形（物理像素）：纯计算定位用，便于单测
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WorkRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

/// 逻辑像素边距按缩放取整为物理像素（边距很小，结果必在 `i32` 范围内）
#[allow(clippy::cast_possible_truncation)]
fn scaled_pixels(logical: f64, scale: f64) -> i32 {
    (logical * scale).round() as i32
}

/// 计算居中坐标：按 `position` 贴工作区上方/下方，`scale` 与 `margin` 为逻辑单位
fn compute_position(
    work: WorkRect,
    size: (i32, i32),
    scale: f64,
    position: IndicatorPosition,
    margin: i32,
) -> (i32, i32) {
    let margin_px = scaled_pixels(f64::from(margin), scale);
    let x = work.x + (work.width - size.0) / 2;
    let y = match position {
        IndicatorPosition::Top => work.y + margin_px,
        IndicatorPosition::Bottom => work.y + work.height - size.1 - margin_px,
    };
    (x, y)
}

/// worker 本地状态：presented / 目标坐标 / 托盘态均只在 worker 内读写
#[allow(clippy::struct_excessive_bools)]
struct WorkerState {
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
    const fn clear_session(&mut self) {
        self.presented = false;
        self.last_non_idle = IndicatorActivity::Idle;
        self.shown_at = None;
        self.pending_show_since = None;
        self.target = None;
    }
}

/// 后台 worker：按 50ms tick 驱动窗口显隐、定位与托盘状态
fn worker_loop(app: &tauri::AppHandle) {
    let mut state = WorkerState::new();
    loop {
        std::thread::sleep(WORKER_TICK);
        let now = Instant::now();
        let service_active = SERVICE_ACTIVE.load(Ordering::Relaxed);
        let enabled = config::show_recording_indicator_cached();
        let raw = IndicatorActivity::from_u8(RAW_ACTIVITY.load(Ordering::Relaxed));

        if !service_active {
            teardown_window(app, &mut state);
            set_overlay_available(false);
            DISPLAY_ACTIVITY.store(IndicatorActivity::Idle.as_u8(), Ordering::Relaxed);
            sync_tray(app, &mut state, false);
            continue;
        }

        let supported = overlay_supported();
        if supported && enabled && state.window.is_none() && !state.create_failed {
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

        let overlay_window_ready = supported && enabled && state.window.is_some();
        set_overlay_available(overlay_window_ready);

        if raw != IndicatorActivity::Idle {
            state.last_active_at = now;
            state.last_non_idle = raw;
        }

        if !overlay_window_ready {
            // 降级平台 / 关闭开关 / 创建失败：以原始状态供主窗口兜底与诊断使用
            if state.presented {
                hide_window(state.window.as_ref());
                state.clear_session();
            }
            DISPLAY_ACTIVITY.store(raw.as_u8(), Ordering::Relaxed);
            sync_tray(app, &mut state, enabled && raw != IndicatorActivity::Idle);
            continue;
        }

        if raw != IndicatorActivity::Idle {
            DISPLAY_ACTIVITY.store(raw.as_u8(), Ordering::Relaxed);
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
            sync_tray(app, &mut state, true);
            continue;
        }

        // 原始活动空闲
        if state.presented {
            let display = state.last_non_idle;
            DISPLAY_ACTIVITY.store(display.as_u8(), Ordering::Relaxed);
            let within_grace = now.duration_since(state.last_active_at) < HIDE_GRACE;
            let min_elapsed = state
                .shown_at
                .is_none_or(|shown| now.duration_since(shown) >= MIN_SHOW);
            if !within_grace && min_elapsed {
                hide_window(state.window.as_ref());
                state.clear_session();
                DISPLAY_ACTIVITY.store(IndicatorActivity::Idle.as_u8(), Ordering::Relaxed);
                sync_tray(app, &mut state, false);
            } else {
                sync_tray(app, &mut state, true);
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
fn set_overlay_available(available: bool) {
    OVERLAY_AVAILABLE.store(available, Ordering::Relaxed);
}

/// 同步托盘录制态（仅在变化时更新）
fn sync_tray(app: &tauri::AppHandle, state: &mut WorkerState, active: bool) {
    if state.tray_active == active {
        return;
    }
    state.tray_active = active;
    crate::cores::tray::set_recording_state(app, active);
}

/// 展示当前会话的悬浮窗：计算坐标 → 定位 → 平台显示 → 锁 Linux 尺寸
fn show_session(app: &tauri::AppHandle, state: &mut WorkerState, now: Instant) {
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
fn hide_window(window: Option<&tauri::WebviewWindow>) {
    let Some(window) = window else {
        return;
    };
    if let Err(err) = hide_overlay(window) {
        log::warn!("failed to hide indicator overlay: {err:#}");
    }
}

/// 停止服务时彻底收尾：隐藏并销毁窗口、清空会话
fn teardown_window(app: &tauri::AppHandle, state: &mut WorkerState) {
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

// ---------------------------------------------------------------------------
// 平台窗口适配（桌面端）
// ---------------------------------------------------------------------------

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn create_overlay(app: &tauri::AppHandle) -> anyhow::Result<tauri::WebviewWindow> {
    use anyhow::Context;

    let window = tauri::WebviewWindowBuilder::new(
        app,
        OVERLAY_LABEL,
        tauri::WebviewUrl::App("indicator".into()),
    )
    .title("ASR Studio Indicator")
    .inner_size(f64::from(OVERLAY_WIDTH), f64::from(OVERLAY_HEIGHT))
    .decorations(false)
    .transparent(transparent_surface())
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(!cfg!(target_os = "linux"))
    .maximizable(false)
    .minimizable(false)
    .closable(false)
    .focused(false)
    .focusable(false)
    .accept_first_mouse(true)
    .visible_on_all_workspaces(true)
    .visible(false)
    .build()
    .context("failed to build indicator window")?;
    #[cfg(target_os = "linux")]
    if let Err(err) = linux::prepare_overlay(&window) {
        let _ = window.destroy();
        return Err(err.context("failed to prepare linux indicator overlay"));
    }
    #[cfg(not(target_os = "linux"))]
    if let Err(err) = window.set_ignore_cursor_events(true) {
        log::warn!("failed to ignore cursor events on indicator: {err:#}");
    }
    Ok(window)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn place_overlay(
    app: &tauri::AppHandle,
    window: &tauri::WebviewWindow,
) -> anyhow::Result<(i32, i32)> {
    // Wayland layer-shell 由合成器按锚点定位：每次显示前按最新配置应用上/下位置与间距，
    // 无法也无需设置绝对坐标
    #[cfg(target_os = "linux")]
    if crate::cores::system::is_wayland_session() {
        linux::apply_wayland_layout(
            window,
            config::indicator_position_cached(),
            config::indicator_margin_cached(),
        )?;
        return Ok((0, 0));
    }
    place_overlay_absolute(app, window)
}

/// 绝对坐标定位：按光标所在显示器 work area 居中，按配置贴上方或下方（X11 / Windows / macOS）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn place_overlay_absolute(
    app: &tauri::AppHandle,
    window: &tauri::WebviewWindow,
) -> anyhow::Result<(i32, i32)> {
    use anyhow::Context;

    let cursor = app
        .cursor_position()
        .context("cursor position unavailable")?;
    let monitor = app
        .monitor_from_point(cursor.x, cursor.y)
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten())
        .context("no monitor available")?;
    let scale = monitor.scale_factor();
    let work = monitor.work_area();
    let work_rect = WorkRect {
        x: work.position.x,
        y: work.position.y,
        width: i32::try_from(work.size.width).unwrap_or(0),
        height: i32::try_from(work.size.height).unwrap_or(0),
    };
    #[cfg(target_os = "linux")]
    window
        .set_size(tauri::LogicalSize::new(
            f64::from(OVERLAY_WIDTH),
            f64::from(OVERLAY_HEIGHT),
        ))
        .context("failed to set indicator logical size")?;
    let inner = window
        .inner_size()
        .context("failed to query indicator size")?;
    let size = (
        i32::try_from(inner.width).unwrap_or(OVERLAY_WIDTH),
        i32::try_from(inner.height).unwrap_or(OVERLAY_HEIGHT),
    );
    let (x, y) = compute_position(
        work_rect,
        size,
        scale,
        config::indicator_position_cached(),
        i32::from(config::indicator_margin_cached()),
    );
    window
        .set_position(tauri::PhysicalPosition::new(x, y))
        .context("failed to set indicator position")?;
    Ok((x, y))
}

#[cfg(target_os = "windows")]
fn show_overlay(window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    use anyhow::Context;

    unsafe extern "system" {
        fn SetWindowPos(
            hwnd: isize,
            hwnd_insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    }
    let hwnd = window.hwnd().context("indicator hwnd unavailable")?;
    let raw = hwnd.0 as isize;
    // 首次显示若走 Tauri show() 会抢焦点：改用 Win32 无激活置顶显示
    unsafe {
        SetWindowPos(raw, -1, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 | 0x0040);
        ShowWindow(raw, 4);
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn hide_overlay(window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    use anyhow::Context;

    unsafe extern "system" {
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    }
    let hwnd = window.hwnd().context("indicator hwnd unavailable")?;
    unsafe {
        ShowWindow(hwnd.0 as isize, 0);
    }
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "android", target_os = "ios")))]
fn show_overlay(window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    window
        .show()
        .map_err(|err| anyhow::anyhow!("failed to show indicator: {err:#}"))
}

#[cfg(not(any(target_os = "windows", target_os = "android", target_os = "ios")))]
fn hide_overlay(window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    window
        .hide()
        .map_err(|err| anyhow::anyhow!("failed to hide indicator: {err:#}"))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn close_overlay(window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    window
        .destroy()
        .map_err(|err| anyhow::anyhow!("failed to destroy indicator: {err:#}"))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn create_overlay(_app: &tauri::AppHandle) -> anyhow::Result<tauri::WebviewWindow> {
    anyhow::bail!("indicator overlay is not supported on mobile")
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn place_overlay(
    _app: &tauri::AppHandle,
    _window: &tauri::WebviewWindow,
) -> anyhow::Result<(i32, i32)> {
    anyhow::bail!("indicator overlay is not supported on mobile")
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn show_overlay(_window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn hide_overlay(_window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn close_overlay(_window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_roundtrips_through_u8() {
        for activity in [
            IndicatorActivity::Idle,
            IndicatorActivity::Recording,
            IndicatorActivity::Recognizing,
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
}
