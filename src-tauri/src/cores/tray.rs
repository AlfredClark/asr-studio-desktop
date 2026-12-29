//! 系统托盘基础设施：图标显隐、tooltip、录制态与菜单安装/刷新。
//!
//! 菜单内容由业务层注册的回调提供（见 `features::tray`），本模块只负责 Tauri 托盘
//! 生命周期与通用交互；这样 `cores` 不需要反向依赖 `features`。
//!
//! 交互约定：左键只做显示（幂等，已在前台则无操作），右键弹菜单；
//! 菜单 `显示/隐藏` 保留显隐切换，图标点击永不隐藏窗口，避免左键误触藏窗。
//! Linux `StatusNotifier/AppIndicator` 不支持禁左键菜单，左键仍可能弹菜单，以菜单为准。
//!
//! 开关控制图标显隐，关闭行为由 `config::coerce_patch` 规整：托盘关闭时“最小化到托盘”
//! 无处可去，落盘前已回落弹窗提示，此处只读生效值，不做二次决策。

use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use rust_i18n::t;
use tauri::{AppHandle, Manager};

/// 托盘图标 id：动态显隐与文案重建经此查找，禁止多处各起一名；
/// 多应用同机共存时 D-Bus `StatusNotifier` 按此 `Id` 区分，必须每应用唯一。
const TRAY_ID: &str = "asr-studio-tray";
/// 显示/隐藏菜单项 id
pub const MENU_TOGGLE: &str = "tray-toggle";
/// 退出菜单项 id
pub const MENU_QUIT: &str = "tray-quit";

/// 业务菜单构建回调：由 `features::tray` 在启动阶段注册
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub type TrayMenuBuilder = fn(&AppHandle) -> anyhow::Result<tauri::menu::Menu<tauri::Wry>>;
/// 业务菜单刷新结果：优先原地更新条目；仅条目集合变化时才替换整棵菜单
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub enum TrayMenuUpdate {
    /// 已原地更新菜单项文案 / 启用态 / 勾选态，不调用 `set_menu`
    InPlace,
    /// 模型或设备条目集合变化，需要安装新菜单
    Replace(tauri::menu::Menu<tauri::Wry>),
}
/// 业务菜单刷新回调：由 `features::tray` 在启动阶段注册
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub type TrayMenuRefresher = fn(&AppHandle) -> anyhow::Result<TrayMenuUpdate>;
/// 业务菜单项点击回调：只处理 `MENU_TOGGLE` / `MENU_QUIT` 之外的 id
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub type TrayMenuEventHandler = fn(&AppHandle, &str);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct TrayCallbacks {
    build_menu: TrayMenuBuilder,
    refresh_menu: TrayMenuRefresher,
    on_menu_event: TrayMenuEventHandler,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
static TRAY_CALLBACKS: OnceLock<TrayCallbacks> = OnceLock::new();

/// 注册业务菜单构建、刷新与点击回调；必须在 `setup` 前调用，重复注册仅记日志
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn register_menu_callbacks(
    build_menu: TrayMenuBuilder,
    refresh_menu: TrayMenuRefresher,
    on_menu_event: TrayMenuEventHandler,
) {
    if TRAY_CALLBACKS
        .set(TrayCallbacks {
            build_menu,
            refresh_menu,
            on_menu_event,
        })
        .is_err()
    {
        log::warn!("tray menu callbacks already registered, keeping existing callbacks");
    }
}

/// 托盘图标资源：专用 `tray.png`（由 `64x64.png` 复制而来，独立演进不跟随打包图标），
/// 编译期打进二进制，不走 `resources` 配置，
/// 故无需改 `tauri.conf.json`、`capabilities` 与 CSP（托盘与退出全在 Rust 侧）。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const TRAY_ICON_BYTES: &[u8] = include_bytes!("../../icons/tray.png");

/// 录制态托盘图标：在常规图标上叠加 Signal Red 圆点，非模板彩色图标
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const TRAY_RECORDING_ICON_BYTES: &[u8] = include_bytes!("../../icons/tray-recording.png");

/// 录制指示是否激活：语言切换重建菜单时据此恢复对应图标与 tooltip
static RECORDING_ACTIVE: AtomicBool = AtomicBool::new(false);

/// 主线程 id：托盘方法内部经 `run_on_main_thread_blocking` 回主线程执行，
/// 若当前已在主线程直接调用会自锁，刷新菜单时据此改走后台线程
#[cfg(not(any(target_os = "android", target_os = "ios")))]
static MAIN_THREAD_ID: OnceLock<std::thread::ThreadId> = OnceLock::new();

/// 菜单刷新合并门闩纯状态：空闲启动；运行中只标记待刷新，当前轮结束后补跑一轮
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Default, PartialEq, Eq)]
struct RefreshGate {
    running: bool,
    pending: bool,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl RefreshGate {
    const fn new() -> Self {
        Self {
            running: false,
            pending: false,
        }
    }

    /// 请求一轮刷新：返回真表示由本次调用启动；运行中只标记待刷新（合并）
    const fn request(&mut self) -> bool {
        if self.running {
            self.pending = true;
            false
        } else {
            self.running = true;
            true
        }
    }

    /// 当前轮完成：有待刷新则保持运行并返回真（补跑一次），否则释放门闩
    const fn finish_pass(&mut self) -> bool {
        if self.pending {
            self.pending = false;
            true
        } else {
            self.running = false;
            false
        }
    }

    /// 异常收尾：释放门闩，避免一次 panic 让后续刷新永久合并丢弃
    const fn abort(&mut self) {
        self.running = false;
        self.pending = false;
    }
}

/// 菜单刷新合并门闩：同一时刻只有一轮刷新在跑步，并发请求合并为待刷新标记
#[cfg(not(any(target_os = "android", target_os = "ios")))]
static REFRESH_GATE: Mutex<RefreshGate> = Mutex::new(RefreshGate::new());

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn lock_refresh_gate() -> std::sync::MutexGuard<'static, RefreshGate> {
    REFRESH_GATE.lock().unwrap_or_else(|poison| {
        log::error!("tray refresh gate lock poisoned, continuing with recovered gate");
        poison.into_inner()
    })
}

/// 抢占刷新起点：空闲返回真（本次负责跑），运行中只登记待刷新并返回假
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn request_refresh() -> bool {
    lock_refresh_gate().request()
}

/// 本轮结束：有待刷新则继续补跑一轮，否则释放门闩
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn finish_refresh_pass() -> bool {
    lock_refresh_gate().finish_pass()
}

/// 刷新线程 panic 兜底：释放门闩，避免后续刷新被永久阻塞
#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct RefreshPanicGuard;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Drop for RefreshPanicGuard {
    fn drop(&mut self) {
        if std::thread::panicking() {
            lock_refresh_gate().abort();
            log::error!("tray menu refresh panicked, releasing refresh gate");
        }
    }
}

/// 构建托盘图标：菜单文案按当前运行时语言生成；开关只控制显隐，图标常驻。
/// 托盘构建失败仅记日志（窗口照常可用，托盘相关入口自动降级为空操作）。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn setup(app: &tauri::App) {
    use tauri::{image::Image, tray::TrayIconBuilder};

    let _ = MAIN_THREAD_ID.set(std::thread::current().id());
    let handle = app.handle();
    let icon = match Image::from_bytes(TRAY_ICON_BYTES) {
        Ok(icon) => icon,
        Err(err) => {
            log::error!("failed to decode tray icon: {err:#}");
            return;
        }
    };
    let Some(callbacks) = TRAY_CALLBACKS.get() else {
        log::error!("failed to build tray menu: menu callbacks not registered");
        return;
    };
    let menu = match (callbacks.build_menu)(handle) {
        Ok(menu) => menu,
        Err(err) => {
            log::error!("failed to build tray menu: {err:#}");
            return;
        }
    };
    let tray = match TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu_event)
        .on_tray_icon_event(on_tray_icon_event)
        .build(handle)
    {
        Ok(tray) => tray,
        Err(err) => {
            log::error!("failed to build tray icon: {err:#}");
            return;
        }
    };
    let enabled = crate::cores::config::load_config(handle).tray_enabled;
    if let Err(err) = tray.set_visible(enabled) {
        log::warn!("failed to apply initial tray visibility: {err:#}");
    }
    if let Err(err) = tray.set_tooltip(Some(t!("tray.idle_tooltip").to_string())) {
        log::warn!("failed to apply initial tray tooltip: {err:#}");
    }
}

/// 托盘菜单事件：切换主窗口显隐，真退出进程（`hide` 只藏窗口，不断进程）；
///
/// 退出走 `quit_app` 统一漏斗：先查杀受管外部子进程（`cores` 不得依赖 `features`，
/// 此处只做进程级兜底；服务状态清理由命令层 `quit_app` 的停服务覆盖）
/// 回调签名由 `TrayIconBuilder` 固定，`event` 按值传递无法避免
#[allow(clippy::needless_pass_by_value)]
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn on_menu_event(app: &AppHandle, event: tauri::menu::MenuEvent) {
    match event.id().as_ref() {
        MENU_TOGGLE => toggle_main_window(app),
        MENU_QUIT => {
            crate::cores::supervised_child::kill_child();
            crate::cores::system::quit_app(app);
        }
        other => {
            if let Some(callbacks) = TRAY_CALLBACKS.get() {
                (callbacks.on_menu_event)(app, other);
            } else {
                log::warn!("unhandled tray menu item: {other}");
            }
        }
    }
}

/// 托盘图标事件：左键只做显示（单击/双击均可，幂等无害，照顾双击习惯）；
/// 右键/中键一律忽略，等平台弹菜单（Linux 启用 ksni 后左键以 `Click` 上报，右键仍弹菜单）
/// 回调签名由 `TrayIconBuilder` 固定，`event` 按值传递无法避免
#[allow(clippy::needless_pass_by_value)]
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn on_tray_icon_event(tray: &tauri::tray::TrayIcon, event: tauri::tray::TrayIconEvent) {
    use tauri::tray::{MouseButton, TrayIconEvent};

    let is_left_show = matches!(
        event,
        TrayIconEvent::Click {
            button: MouseButton::Left,
            ..
        } | TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        }
    );
    if is_left_show {
        show_main_window(tray.app_handle());
    }
}

/// 显示主窗口并聚焦：最小化先恢复，已在前台则为空操作；永不隐藏窗口
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        log::warn!("main window not found for tray show");
        return;
    };
    if let Err(err) = window.unminimize().and_then(|()| window.show()) {
        log::warn!("failed to show main window from tray: {err:#}");
        return;
    }
    let _ = window.set_focus();
}

/// 切换主窗口显隐：仅托盘菜单调用，图标点击永不经此隐藏窗口
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn toggle_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        log::warn!("main window not found for tray toggle");
        return;
    };
    if window.is_visible().unwrap_or(true) {
        if let Err(err) = window.hide() {
            log::warn!("failed to hide main window from tray: {err:#}");
        }
        return;
    }
    if let Err(err) = window.unminimize().and_then(|()| window.show()) {
        log::warn!("failed to show main window from tray: {err:#}");
        return;
    }
    let _ = window.set_focus();
}

/// 设置托盘图标显隐；托盘不存在（如构建失败）时记日志后跳过
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn set_visible(app: &AppHandle, visible: bool) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        log::warn!("tray icon not found when applying visibility");
        return;
    };
    if let Err(err) = tray.set_visible(visible) {
        log::warn!("failed to set tray visibility: {err:#}");
    }
}

/// 用业务层回调重建托盘菜单快照；托盘不存在或回调未注册时静默跳过。
///
/// 合并门闩保证不重入刷新：空闲请求启动一轮；刷新进行中只登记待刷新，当前轮结束后补跑一次。
/// 主线程调用转交后台线程并立即返回，绝不阻塞主线程。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn refresh_menu(app: &AppHandle) {
    if !request_refresh() {
        return;
    }
    // 托盘 API 会阻塞等待主线程执行；已在主线程时转交后台线程，避免自锁
    if MAIN_THREAD_ID
        .get()
        .is_some_and(|main| *main == std::thread::current().id())
    {
        let app = app.clone();
        if let Err(err) = std::thread::Builder::new()
            .name("tray-menu-refresh".into())
            .spawn(move || run_refresh_worker(&app))
        {
            log::warn!("failed to spawn tray menu refresh thread: {err:#}");
            lock_refresh_gate().abort();
        }
        return;
    }
    run_refresh_worker(app);
}

/// 刷新循环：每轮结束检查合并标记，有待刷新则再跑一轮；panic 由门闩守卫兜底释放
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn run_refresh_worker(app: &AppHandle) {
    let _panic_guard = RefreshPanicGuard;
    loop {
        refresh_menu_now(app);
        if !finish_refresh_pass() {
            break;
        }
    }
}

/// 实际重建并安装菜单快照：调用方不得持有主线程（见 `refresh_menu`）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn refresh_menu_now(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let Some(callbacks) = TRAY_CALLBACKS.get() else {
        return;
    };
    match (callbacks.refresh_menu)(app) {
        Ok(TrayMenuUpdate::InPlace) => {}
        Ok(TrayMenuUpdate::Replace(menu)) => {
            if let Err(err) = tray.set_menu(Some(menu)) {
                log::warn!("failed to apply rebuilt tray menu via set_menu: {err:#}");
            }
        }
        Err(err) => {
            log::warn!("failed to build tray menu during refresh: {err:#}");
        }
    }
    apply_recording_state(app, RECORDING_ACTIVE.load(Ordering::Relaxed));
}

/// 切换托盘录制态：更新图标与 tooltip；托盘不存在或解码失败只记日志
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn apply_recording_state(app: &AppHandle, active: bool) {
    use tauri::image::Image;

    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let bytes = if active {
        TRAY_RECORDING_ICON_BYTES
    } else {
        TRAY_ICON_BYTES
    };
    match Image::from_bytes(bytes) {
        Ok(icon) => {
            if let Err(err) = tray.set_icon(Some(icon)) {
                log::warn!("failed to apply tray recording icon: {err:#}");
            }
        }
        Err(err) => log::warn!("failed to decode tray recording icon: {err:#}"),
    }
    let tooltip = if active {
        t!("tray.recording_tooltip").to_string()
    } else {
        t!("tray.idle_tooltip").to_string()
    };
    if let Err(err) = tray.set_tooltip(Some(tooltip)) {
        log::warn!("failed to apply tray recording tooltip: {err:#}");
    }
}

/// 设置托盘录制态；托盘不存在时静默跳过（图标与 tooltip 随语言切换刷新）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn set_recording_state(app: &AppHandle, active: bool) {
    RECORDING_ACTIVE.store(active, Ordering::Relaxed);
    apply_recording_state(app, active);
}

/// 移动端无系统托盘：以下皆为空操作，保证 `config` 副作用调用方无需 `cfg` 分支
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn setup(_app: &tauri::App) {}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::RefreshGate;

    #[test]
    fn refresh_gate_runs_when_idle() {
        let mut gate = RefreshGate::new();
        assert!(gate.request());
        assert!(gate.running);
        assert!(!gate.pending);
        assert!(!gate.finish_pass());
        assert!(!gate.running);
        // 释放后可再次启动空闲刷新
        assert!(gate.request());
    }

    #[test]
    fn refresh_gate_coalesces_requests_while_running() {
        let mut gate = RefreshGate::new();
        assert!(gate.request());
        assert!(!gate.request());
        assert!(!gate.request());
        assert!(gate.pending);
        // 当前轮结束后只补跑一次，多个请求合并为一个标记
        assert!(gate.finish_pass());
        assert!(gate.running);
        assert!(!gate.pending);
        assert!(!gate.finish_pass());
        assert!(!gate.running);
    }

    #[test]
    fn refresh_gate_handles_request_during_rerun() {
        let mut gate = RefreshGate::new();
        assert!(gate.request());
        assert!(!gate.request());
        assert!(gate.finish_pass());
        // 补跑期间的新请求再次合并，结束后再补跑一轮
        assert!(!gate.request());
        assert!(gate.finish_pass());
        assert!(!gate.finish_pass());
    }

    #[test]
    fn refresh_gate_abort_releases_stuck_state() {
        let mut gate = RefreshGate::new();
        assert!(gate.request());
        assert!(!gate.request());
        gate.abort();
        assert!(!gate.running);
        assert!(!gate.pending);
        assert!(gate.request());
    }
}

/// 移动端无系统托盘：以下皆为空操作，保证 `config` 副作用调用方无需 `cfg` 分支
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn set_visible(_app: &AppHandle, _visible: bool) {}

/// 移动端无系统托盘：以下皆为空操作，保证 `config` 副作用调用方无需 `cfg` 分支
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn refresh_menu(_app: &AppHandle) {}

/// 移动端无系统托盘：以下皆为空操作，保证 `config` 副作用调用方无需 `cfg` 分支
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn set_recording_state(_app: &AppHandle, _active: bool) {}
