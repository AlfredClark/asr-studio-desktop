//! 录制/识别状态指示：维护活动状态、实时音频电平与悬浮窗生命周期。
//!
//! 后端是活动状态的唯一来源：`audio` 与 `asr` 在生命周期节点调用本模块的钩子，
//! 前端通过只读快照命令轮询展示，避免新增 capabilities / Tauri 事件契约。
//! 悬浮窗由后台 worker 统一管理：支持平台预创建并显示；Linux Wayland 在合成器支持
//! layer-shell 且系统库可用时原生显示，否则与移动端一起降级为主窗口内指示与托盘状态；
//! macOS 全屏 Spaces 不显示悬浮窗属已知限制。

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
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
/// 通知正文最大字符数：超出截断并加省略号，避免大文本在快照轮询中反复传输
const NOTICE_TEXT_MAX_CHARS: usize = 120;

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
    /// 正在执行指令（匹配或回放阶段）
    ExecutingDirective,
    /// 短暂通知（如快捷收录结果）
    Notice,
}

impl IndicatorActivity {
    /// 转为原子存储值
    const fn as_u8(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Recording => 1,
            Self::Recognizing => 2,
            Self::ExecutingDirective => 3,
            Self::Notice => 4,
        }
    }

    /// 从原子值恢复；未知值回落空闲
    const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Recording,
            2 => Self::Recognizing,
            3 => Self::ExecutingDirective,
            4 => Self::Notice,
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

/// 短暂通知类型：决定前端文案（收录结果 / 指令执行结果 / 指令未命中）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorNoticeKind {
    /// 快捷收录结果
    QuickLexicon,
    /// 指令执行结果
    Directive,
    /// 指令未命中
    DirectiveMissed,
}

/// 结构化通知载荷：后端只提供类型与业务文本，具体文案由前端 i18n 组装
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct IndicatorNotice {
    /// 通知类型
    pub kind: IndicatorNoticeKind,
    /// 业务文本（实际新增词条或指令名）
    pub text: String,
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
    /// 当前通知（仅通知态有值）
    pub notice: Option<IndicatorNotice>,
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

/// 短暂通知展示项：类型、文本与过期时间；过期后保留文本直到浮窗完成隐藏
#[derive(Debug, Clone, PartialEq, Eq)]
struct NoticeEntry {
    kind: IndicatorNoticeKind,
    text: String,
    expires_at: Instant,
}

/// 通知开关快照：纯状态转换只读入参，不直接访问全局配置
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct NoticeSwitches {
    quick_lexicon: bool,
    directive: bool,
}

impl NoticeSwitches {
    const fn kind_enabled(self, kind: IndicatorNoticeKind) -> bool {
        match kind {
            IndicatorNoticeKind::QuickLexicon => self.quick_lexicon,
            IndicatorNoticeKind::Directive | IndicatorNoticeKind::DirectiveMissed => self.directive,
        }
    }
}

/// 通知状态转换输入快照：当前原始活动、开关、时长与时间输入
#[derive(Debug, Clone, Copy)]
struct NoticeContext {
    raw_activity: IndicatorActivity,
    service_active: bool,
    switches: NoticeSwitches,
    duration: Duration,
    now: Instant,
}

impl NoticeContext {
    fn expires_at(self) -> Instant {
        self.now + self.duration
    }
}

/// 通知协调器纯状态：当前通知 + 忙碌期暂存的快捷收录通知
#[derive(Debug, Default, PartialEq, Eq)]
struct NoticeCoordinator {
    notice: Option<NoticeEntry>,
    pending_quick: Option<String>,
}

impl NoticeCoordinator {
    const fn new() -> Self {
        Self {
            notice: None,
            pending_quick: None,
        }
    }

    fn clear_notice(&mut self) {
        self.notice = None;
    }

    fn clear_pending(&mut self) {
        self.pending_quick = None;
    }

    fn reset(&mut self) {
        self.clear_notice();
        self.clear_pending();
    }

    /// 当前通知副本：供快照读取
    fn display_notice(&self) -> Option<IndicatorNotice> {
        self.notice.as_ref().map(|notice| IndicatorNotice {
            kind: notice.kind,
            text: notice.text.clone(),
        })
    }

    /// 当前生效通知是否仍被对应提醒开关允许
    fn active_notice_enabled(&self, switches: NoticeSwitches) -> bool {
        self.notice
            .as_ref()
            .is_some_and(|notice| switches.kind_enabled(notice.kind))
    }

    /// 指令执行开始：服务运行且当前空闲 / 通知态时清通知并返回执行态
    fn begin_directive(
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
    fn show(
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
    fn expire(&self, ctx: NoticeContext) -> Option<IndicatorActivity> {
        if ctx.raw_activity != IndicatorActivity::Notice {
            return None;
        }
        let should_expire = self.notice.as_ref().is_none_or(|notice| {
            ctx.now >= notice.expires_at || !ctx.switches.kind_enabled(notice.kind)
        });
        should_expire.then_some(IndicatorActivity::Idle)
    }

    /// 补发待显示的快捷收录通知：仅空闲且开关开启时消费暂存，返回 (是否补发, 新活动)
    fn promote(&mut self, ctx: NoticeContext) -> (bool, Option<IndicatorActivity>) {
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
static NOTICE_STATE: Mutex<NoticeCoordinator> = Mutex::new(NoticeCoordinator::new());

fn notice_state() -> std::sync::MutexGuard<'static, NoticeCoordinator> {
    NOTICE_STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 清空通知文案与过期状态
fn clear_notice() {
    notice_state().clear_notice();
}

/// 当前通知副本
fn current_notice() -> Option<IndicatorNotice> {
    notice_state().display_notice()
}

/// 当前配置开关快照
fn current_switches() -> NoticeSwitches {
    NoticeSwitches {
        quick_lexicon: config::show_quick_lexicon_notice_cached(),
        directive: config::show_directive_notice_cached(),
    }
}

/// 提醒展示时长
fn notice_duration() -> Duration {
    Duration::from_millis(u64::from(config::quick_lexicon_notice_duration_ms_cached()))
}

/// 按当前原子状态与时间组装纯转换输入
fn notice_context(raw: IndicatorActivity, now: Instant) -> NoticeContext {
    NoticeContext {
        raw_activity: raw,
        service_active: SERVICE_ACTIVE.load(Ordering::Relaxed),
        switches: current_switches(),
        duration: notice_duration(),
        now,
    }
}

/// 是否为指令类通知（完成或未命中），用于执行态接管与优先级判断
const fn is_directive_notice(kind: IndicatorNoticeKind) -> bool {
    matches!(
        kind,
        IndicatorNoticeKind::Directive | IndicatorNoticeKind::DirectiveMissed
    )
}

/// 当前生效通知是否仍被对应提醒开关允许
fn active_notice_enabled() -> bool {
    notice_state().active_notice_enabled(current_switches())
}

/// 截断通知文本：去首尾空白，超长按字符边界截断并追加省略号
fn truncate_notice_text(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= NOTICE_TEXT_MAX_CHARS {
        return trimmed.to_owned();
    }
    let mut out: String = trimmed.chars().take(NOTICE_TEXT_MAX_CHARS - 1).collect();
    out.push('…');
    out
}

/// 通知来源是否允许：空闲/通知态任意通知；指令执行态仅允许指令类通知接管
const fn notice_source_allowed(raw: IndicatorActivity, kind: IndicatorNoticeKind) -> bool {
    match raw {
        IndicatorActivity::Idle | IndicatorActivity::Notice => true,
        IndicatorActivity::ExecutingDirective => is_directive_notice(kind),
        IndicatorActivity::Recording | IndicatorActivity::Recognizing => false,
    }
}

/// 通用短暂通知：只做取上下文 + 加锁 + 调纯转换 + 写回原子活动
fn show_notice(kind: IndicatorNoticeKind, text: &str) {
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
fn promote_pending_quick_notice(now: Instant) -> bool {
    let raw = current_raw_activity();
    let ctx = notice_context(raw, now);
    let (promoted, activity) = notice_state().promote(ctx);
    if let Some(activity) = activity {
        set_raw_activity(activity);
    }
    promoted
}

/// 到期或对应提醒开关关闭时结束后台通知态；只读判断后写回原子状态
fn expire_notice_if_due(now: Instant) {
    let raw = current_raw_activity();
    let ctx = notice_context(raw, now);
    let action = notice_state().expire(ctx);
    if let Some(activity) = action {
        set_raw_activity(activity);
    }
}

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

/// 读取原始活动状态
fn current_raw_activity() -> IndicatorActivity {
    IndicatorActivity::from_u8(RAW_ACTIVITY.load(Ordering::Relaxed))
}

/// 写入原始活动状态
fn set_raw_activity(activity: IndicatorActivity) {
    RAW_ACTIVITY.store(activity.as_u8(), Ordering::Relaxed);
}

/// 重置活动状态与电平（活动结束/服务停止）
fn reset_activity() {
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
fn on_recognizing_started(kind: IndicatorRecognitionKind) {
    notice_state().clear_notice();
    RECOGNIZING_KIND.store(kind.as_u8(), Ordering::Relaxed);
    set_raw_activity(IndicatorActivity::Recognizing);
}

/// 识别结束：仅从 `Recognizing` 回到 `Idle`
fn on_recognizing_stopped() {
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
static SEED_ONCE: OnceLock<()> = OnceLock::new();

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
const fn effective_activity(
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
const fn is_recording_activity(activity: IndicatorActivity) -> bool {
    matches!(
        activity,
        IndicatorActivity::Recording
            | IndicatorActivity::Recognizing
            | IndicatorActivity::ExecutingDirective
    )
}

/// 隐藏宽限期只覆盖录音→识别的短暂空档；执行态与通知结束时不再额外停留
const fn hide_grace_applies(display: IndicatorActivity) -> bool {
    matches!(
        display,
        IndicatorActivity::Recording | IndicatorActivity::Recognizing
    )
}

/// 待显示快捷收录通知的补发时机：原始状态空闲且已离开录音→识别宽限期
fn pending_notice_can_promote(
    raw: IndicatorActivity,
    last_non_idle: IndicatorActivity,
    in_hide_grace: bool,
) -> bool {
    raw == IndicatorActivity::Idle && !(hide_grace_applies(last_non_idle) && in_hide_grace)
}

/// 后台 worker：按 50ms tick 驱动窗口显隐、定位与托盘状态
fn worker_loop(app: &tauri::AppHandle) {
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
        for (raw, service_active, quick_enabled, text, expected_promoted, expected_pending) in cases
        {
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
}
