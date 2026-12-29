//! 悬浮窗平台适配：窗口创建、定位、显示隐藏与几何计算。

use crate::cores::config::{self, IndicatorPosition};

#[cfg(target_os = "linux")]
use super::linux;
use super::{OVERLAY_HEIGHT, OVERLAY_LABEL, OVERLAY_WIDTH};

pub fn transparent_surface() -> bool {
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
pub fn opaque_surface() -> bool {
    cfg!(target_os = "linux") && !transparent_surface()
}

/// 当前平台是否支持悬浮窗：Windows / macOS / Linux X11 支持；Linux Wayland 在合成器支持
/// layer-shell 且系统库可用时支持，否则降级；移动端不支持
pub fn overlay_supported() -> bool {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// 逻辑像素边距按缩放取整为物理像素（边距很小，结果必在 `i32` 范围内）
#[allow(clippy::cast_possible_truncation)]
pub fn scaled_pixels(logical: f64, scale: f64) -> i32 {
    (logical * scale).round() as i32
}

/// 计算居中坐标：按 `position` 贴工作区上方/下方，`scale` 与 `margin` 为逻辑单位
pub fn compute_position(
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
// ---------------------------------------------------------------------------
// 平台窗口适配（桌面端）
// ---------------------------------------------------------------------------
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn create_overlay(app: &tauri::AppHandle) -> anyhow::Result<tauri::WebviewWindow> {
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
pub fn place_overlay(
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
pub fn place_overlay_absolute(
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
pub fn show_overlay(window: &tauri::WebviewWindow) -> anyhow::Result<()> {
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
pub fn hide_overlay(window: &tauri::WebviewWindow) -> anyhow::Result<()> {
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
pub fn show_overlay(window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    window
        .show()
        .map_err(|err| anyhow::anyhow!("failed to show indicator: {err:#}"))
}

#[cfg(not(any(target_os = "windows", target_os = "android", target_os = "ios")))]
pub fn hide_overlay(window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    window
        .hide()
        .map_err(|err| anyhow::anyhow!("failed to hide indicator: {err:#}"))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn close_overlay(window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    window
        .destroy()
        .map_err(|err| anyhow::anyhow!("failed to destroy indicator: {err:#}"))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn create_overlay(_app: &tauri::AppHandle) -> anyhow::Result<tauri::WebviewWindow> {
    anyhow::bail!("indicator overlay is not supported on mobile")
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn place_overlay(
    _app: &tauri::AppHandle,
    _window: &tauri::WebviewWindow,
) -> anyhow::Result<(i32, i32)> {
    anyhow::bail!("indicator overlay is not supported on mobile")
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn show_overlay(_window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn hide_overlay(_window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn close_overlay(_window: &tauri::WebviewWindow) -> anyhow::Result<()> {
    Ok(())
}
