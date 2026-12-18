//! Linux 悬浮窗平台适配：X11 保留绝对坐标定位；Wayland 通过动态加载 `libgtk-layer-shell`
//! 把创建后尚未 realize 的 GTK 窗口转为 `zwlr_layer_shell_v1` 表面，实现按配置贴上方/下方
//! 居中、置顶、不抢焦点与鼠标穿透；库缺失或合成器不支持时失败并由上层回退主窗口兜底。

use std::ffi::{c_char, c_int, c_void};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, bail};
use gtk::glib::object::ObjectType as _;
use gtk::prelude::{GtkWindowExt, WidgetExt};
use tauri::WebviewWindow;

use super::{OVERLAY_HEIGHT, OVERLAY_WIDTH};
use crate::cores::config::IndicatorPosition;

/// Wayland layer-shell 探测缓存：0 未知 / 1 可用 / 2 不可用
static WAYLAND_STATUS: AtomicU8 = AtomicU8::new(STATUS_UNKNOWN);
const STATUS_UNKNOWN: u8 = 0;
const STATUS_AVAILABLE: u8 = 1;
const STATUS_UNAVAILABLE: u8 = 2;

/// 主线程平台配置等待上限：超时直接回退，避免阻塞 worker
const MAIN_THREAD_TIMEOUT: Duration = Duration::from_secs(3);

/// gtk-layer-shell 枚举值（与头文件保持一致，避免为几个常量引入新 crate）
const LAYER_OVERLAY: c_int = 3;
const EDGE_TOP: c_int = 2;
const EDGE_BOTTOM: c_int = 3;
const KEYBOARD_NONE: c_int = 0;

/// 动态加载得到的 gtk-layer-shell 函数表：句柄进程级常驻，函数指针始终有效
struct LayerShell {
    is_supported: unsafe extern "C" fn() -> c_int,
    set_namespace: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    init_for_window: unsafe extern "C" fn(*mut c_void),
    set_layer: unsafe extern "C" fn(*mut c_void, c_int),
    set_anchor: unsafe extern "C" fn(*mut c_void, c_int, c_int),
    set_margin: unsafe extern "C" fn(*mut c_void, c_int, c_int),
    set_exclusive_zone: unsafe extern "C" fn(*mut c_void, c_int),
    set_keyboard_mode: unsafe extern "C" fn(*mut c_void, c_int),
}

static LAYER_SHELL: OnceLock<Option<LayerShell>> = OnceLock::new();

/// 读取缓存的函数表；首次调用动态打开 `libgtk-layer-shell.so.0`（不强制链接，缺失可回退）
fn layer_shell() -> Option<&'static LayerShell> {
    LAYER_SHELL.get_or_init(load_layer_shell).as_ref()
}

/// 动态加载 gtk-layer-shell 函数表；句柄不关闭，保证函数指针在进程内长期有效
fn load_layer_shell() -> Option<LayerShell> {
    macro_rules! load_symbol {
        ($handle:expr, $name:literal, $ty:ty) => {{
            let symbol = unsafe { libc::dlsym($handle, $name.as_ptr()) };
            if symbol.is_null() {
                log::warn!(
                    "gtk-layer-shell symbol missing: {}",
                    $name.to_str().unwrap_or("?")
                );
                return None;
            }
            let function: $ty = unsafe { std::mem::transmute::<*mut c_void, $ty>(symbol) };
            function
        }};
    }

    let handle = unsafe {
        libc::dlopen(
            c"libgtk-layer-shell.so.0".as_ptr(),
            libc::RTLD_NOW | libc::RTLD_LOCAL,
        )
    };
    if handle.is_null() {
        log::warn!("libgtk-layer-shell.so.0 unavailable; wayland overlay disabled");
        return None;
    }
    // 可选符号：旧版库缺失时仍可正常跑 layer-shell，仅失去 KWin 窗口类型声明
    let set_namespace = {
        let symbol = unsafe { libc::dlsym(handle, c"gtk_layer_set_namespace".as_ptr()) };
        if symbol.is_null() {
            None
        } else {
            Some(unsafe {
                std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *const c_char)>(
                    symbol,
                )
            })
        }
    };
    Some(LayerShell {
        is_supported: load_symbol!(
            handle,
            c"gtk_layer_is_supported",
            unsafe extern "C" fn() -> c_int
        ),
        set_namespace,
        init_for_window: load_symbol!(
            handle,
            c"gtk_layer_init_for_window",
            unsafe extern "C" fn(*mut c_void)
        ),
        set_layer: load_symbol!(
            handle,
            c"gtk_layer_set_layer",
            unsafe extern "C" fn(*mut c_void, c_int)
        ),
        set_anchor: load_symbol!(
            handle,
            c"gtk_layer_set_anchor",
            unsafe extern "C" fn(*mut c_void, c_int, c_int)
        ),
        set_margin: load_symbol!(
            handle,
            c"gtk_layer_set_margin",
            unsafe extern "C" fn(*mut c_void, c_int, c_int)
        ),
        set_exclusive_zone: load_symbol!(
            handle,
            c"gtk_layer_set_exclusive_zone",
            unsafe extern "C" fn(*mut c_void, c_int)
        ),
        set_keyboard_mode: load_symbol!(
            handle,
            c"gtk_layer_set_keyboard_mode",
            unsafe extern "C" fn(*mut c_void, c_int)
        ),
    })
}

/// Wayland layer-shell 可用性：未知时乐观返回真，由首次创建窗口探测并缓存结果
pub(super) fn wayland_available() -> bool {
    if !crate::cores::system::is_wayland_session() {
        return true;
    }
    WAYLAND_STATUS.load(Ordering::Relaxed) != STATUS_UNAVAILABLE
}

/// 标记 Wayland layer-shell 不可用：后续会话直接走主窗口兜底，不再重复创建窗口
fn mark_unavailable() {
    WAYLAND_STATUS.store(STATUS_UNAVAILABLE, Ordering::Relaxed);
}

/// 在创建隐藏窗口后经主线程完成平台配置：Wayland 初始化 layer-shell，所有 Linux 窗口映射时开启鼠标穿透
pub(super) fn prepare_overlay(window: &WebviewWindow) -> anyhow::Result<()> {
    let (tx, rx) = mpsc::channel();
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let _ = tx.send(prepare_on_main(&target));
        })
        .map_err(|err| anyhow::anyhow!("failed to schedule indicator platform setup: {err:#}"))?;
    rx.recv_timeout(MAIN_THREAD_TIMEOUT)
        .map_err(|_| anyhow::anyhow!("timed out waiting for indicator platform setup"))?
}

/// 每次显示前按最新配置更新 layer-shell 锚点与边距（主线程执行；隐藏窗口在下次映射时生效）
pub(super) fn apply_wayland_layout(
    window: &WebviewWindow,
    position: IndicatorPosition,
    margin: u16,
) -> anyhow::Result<()> {
    let (tx, rx) = mpsc::channel();
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let result = (|| {
                let lib =
                    layer_shell().ok_or_else(|| anyhow::anyhow!("gtk-layer-shell unavailable"))?;
                let gtk_window = target
                    .gtk_window()
                    .context("indicator gtk window unavailable")?;
                apply_layout(lib, &gtk_window, position, margin);
                Ok(())
            })();
            let _ = tx.send(result);
        })
        .map_err(|err| anyhow::anyhow!("failed to schedule indicator layout: {err:#}"))?;
    rx.recv_timeout(MAIN_THREAD_TIMEOUT)
        .map_err(|_| anyhow::anyhow!("timed out waiting for indicator layout"))?
}

/// 主线程侧配置入口：必须在 GTK 主线程与窗口首次 realize 之前执行
fn prepare_on_main(window: &WebviewWindow) -> anyhow::Result<()> {
    let gtk_window = window
        .gtk_window()
        .context("indicator gtk window unavailable")?;
    if crate::cores::system::is_wayland_session() && !configure_wayland(&gtk_window) {
        bail!("wayland layer-shell unavailable for indicator overlay");
    }
    // 映射时写入空输入区域：Wayland layer surface 与 X11 通用；
    // 隐藏窗口此时尚未 realize，不能在创建期直接调用 Tauri 光标的忽略接口
    gtk_window.connect_map(|widget| {
        if let Some(gdk_window) = widget.window() {
            gdk_window.set_pass_through(true);
        }
    });
    Ok(())
}

/// 按配置设置 layer-shell 单边锚定（上方或下方）与对应边距，另一边锚点与边距清零
fn apply_layout(
    lib: &LayerShell,
    gtk_window: &gtk::ApplicationWindow,
    position: IndicatorPosition,
    margin: u16,
) {
    let window_ptr = gtk_window.as_ptr().cast::<c_void>();
    let on_top = matches!(position, IndicatorPosition::Top);
    let margin = c_int::from(margin);
    let (top_anchor, bottom_anchor) = if on_top { (1, 0) } else { (0, 1) };
    let (top_margin, bottom_margin) = if on_top { (margin, 0) } else { (0, margin) };
    unsafe {
        (lib.set_anchor)(window_ptr, EDGE_TOP, top_anchor);
        (lib.set_anchor)(window_ptr, EDGE_BOTTOM, bottom_anchor);
        (lib.set_margin)(window_ptr, EDGE_TOP, top_margin);
        (lib.set_margin)(window_ptr, EDGE_BOTTOM, bottom_margin);
    }
}

/// 将 GTK 窗口配置为 Wayland layer surface：按缓存配置贴上方/下方、OVERLAY 层、无键盘交互
fn configure_wayland(gtk_window: &gtk::ApplicationWindow) -> bool {
    let Some(lib) = layer_shell() else {
        mark_unavailable();
        return false;
    };
    if gtk_window.is_realized() {
        log::warn!(
            "indicator window realized before layer-shell setup; using main-window fallback"
        );
        mark_unavailable();
        return false;
    }
    let supported = unsafe { (lib.is_supported)() };
    if supported == 0 {
        log::warn!("wayland compositor lacks zwlr_layer_shell_v1; using main-window fallback");
        mark_unavailable();
        return false;
    }
    let window_ptr = gtk_window.as_ptr().cast::<c_void>();
    unsafe {
        (lib.init_for_window)(window_ptr);
    }
    // KWin 按 layer-shell namespace（scope）映射窗口类型：声明为 on-screen-display，
    // 让“变暗非活动窗口”效果跳过本浮窗，避免整窗降亮去饱和；
    // 必须在 init_for_window 之后调用（库内部依赖已创建的 layer surface 对象）
    if let Some(set_namespace) = lib.set_namespace {
        unsafe {
            set_namespace(window_ptr, c"on-screen-display".as_ptr());
        }
    }
    unsafe {
        (lib.set_layer)(window_ptr, LAYER_OVERLAY);
        (lib.set_exclusive_zone)(window_ptr, 0);
        (lib.set_keyboard_mode)(window_ptr, KEYBOARD_NONE);
    }
    apply_layout(
        lib,
        gtk_window,
        crate::cores::config::indicator_position_cached(),
        crate::cores::config::indicator_margin_cached(),
    );
    // gtk-layer-shell 强制固定尺寸：size request + resize(1,1) 让请求立即生效；
    // 禁止缩放避免窗口被拉伸，260×44 与前端 HUD 尺寸一致
    gtk_window.set_size_request(OVERLAY_WIDTH, OVERLAY_HEIGHT);
    gtk_window.resize(1, 1);
    gtk_window.set_resizable(false);
    WAYLAND_STATUS.store(STATUS_AVAILABLE, Ordering::Relaxed);
    log::info!("indicator overlay enabled via wayland layer-shell");
    true
}
