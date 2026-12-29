//! 录制指示命令：悬浮页与主窗口兜底共用的只读快照与就绪标记，逻辑在 `features::indicator`。

use crate::cores::types::CommandResult;
use crate::features::indicator::{self, IndicatorSnapshot};

/// 读取当前指示快照（展示态、最新电平、悬浮窗能力与开关）；纯原子读
#[tauri::command]
pub fn indicator_snapshot() -> CommandResult<IndicatorSnapshot> {
    Ok(indicator::snapshot())
}

/// 悬浮页挂载并完成首次渲染后调用，worker 据此放行首次显示
#[tauri::command]
pub fn indicator_overlay_ready() -> CommandResult<()> {
    indicator::mark_overlay_ready();
    Ok(())
}

/// 指令转写成功后进入执行态：覆盖匹配与回放阶段，避免浮窗先隐藏再显示
#[tauri::command]
pub fn begin_directive_execution() -> CommandResult<()> {
    indicator::begin_directive_execution();
    Ok(())
}

/// 结束指令执行态：未进入完成通知时清空，已进入通知时保持不动
#[tauri::command]
pub fn finish_directive_execution() -> CommandResult<()> {
    indicator::finish_directive_execution();
    Ok(())
}

/// 指令回放成功后显示短暂提醒（仅快捷指令触发路径调用；不改变指令回放结果）
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub fn notify_directive_executed(name: String) -> CommandResult<()> {
    indicator::show_directive_notice(&name);
    Ok(())
}
