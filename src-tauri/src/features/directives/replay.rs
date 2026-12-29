//! 指令回放：文本指令复用输出链路，按键指令逐事件回放。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::cores::directives::{ActionDirection, Directive};
use crate::cores::foreground_io;
use crate::features::output::OutputReport;

use super::keymap::enigo_key;
use super::validation::{check_actions_balanced, check_operation};

/// 指令回放结果：按键模式计事件数，文本模式携带输出报告
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ReplayReport {
    /// 成功执行的按键事件数；文本模式为 0
    pub executed: u32,
    /// 文本插入的输出报告；按键模式为 `None`
    pub output: Option<OutputReport>,
}

/// 文本指令投递：复用输出链路；由调用方已持有前台输入锁时使用
pub fn replay_text_directive(
    directive: &Directive,
    text: &str,
    output: impl FnOnce(&str) -> anyhow::Result<OutputReport>,
) -> anyhow::Result<ReplayReport> {
    // 存量文件可被手改，文本模式先重验操作载荷再投递
    check_operation(&directive.actions, Some(text))?;
    let output = output(text)?;
    Ok(ReplayReport {
        executed: 0,
        output: Some(output),
    })
}

/// 回放指令：文本模式复用服务输出链路；按键模式逐事件回放（每个事件前等待 `interval_ms`）。
/// 未知键直接拒绝；中途失败时补放残留按下，避免用户键盘"粘键"。调用方在 `spawn_blocking` 内执行。
///
/// 最外层统一持有进程级前台输入锁；文本模式调用已解锁的 `output_text_unlocked`，避免重复加锁死锁。
/// 仅桌面端，移动端无此能力
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn replay_directive(app: &tauri::AppHandle, id: &str) -> anyhow::Result<ReplayReport> {
    let directive = {
        let data = crate::cores::directives::load_data(app);
        let Some(directive) = data.directives.iter().find(|item| item.id == id).cloned() else {
            anyhow::bail!("unknown directive");
        };
        if !directive.enabled {
            anyhow::bail!("directive is disabled");
        }
        directive
    };
    let _guard = foreground_io::lock();
    if let Some(text) = directive.insert_text.as_deref() {
        return replay_text_directive(&directive, text, |text| {
            crate::features::output::output_text_unlocked(app, text)
        });
    }
    // 存量文件可被手改，重放前重验平衡与映射，未按第一个键前全部拦下
    check_actions_balanced(&directive.actions)?;
    for action in &directive.actions {
        if enigo_key(&action.key).is_none() {
            anyhow::bail!("unknown directive key");
        }
    }
    let wait = std::time::Duration::from_millis(u64::from(directive.interval_ms));
    let mut executed = 0_u32;
    let mut held: Vec<enigo::Key> = Vec::new();
    // 逐键进出句柄：等待在借用之外，不长持 `RefCell` 借用，避免阻塞同期输出任务；
    // 单键失败即停，残留按下走下方补放
    let mut result: anyhow::Result<()> = Ok(());
    for action in &directive.actions {
        std::thread::sleep(wait);
        let Some(key) = enigo_key(&action.key) else {
            result = Err(anyhow::anyhow!("unknown key"));
            break;
        };
        let direction = match action.direction {
            ActionDirection::Press => enigo::Direction::Press,
            ActionDirection::Release => enigo::Direction::Release,
        };
        let step: anyhow::Result<()> = crate::features::output::with_enigo(|enigo| {
            use enigo::Keyboard;
            enigo
                .key(key, direction)
                .map_err(|err| anyhow::anyhow!("failed to replay key: {err:#}"))?;
            Ok(())
        });
        if let Err(err) = step {
            result = Err(err);
            break;
        }
        match direction {
            enigo::Direction::Press => held.push(key),
            enigo::Direction::Release => held.retain(|held_key| *held_key != key),
            enigo::Direction::Click => {}
        }
        executed = executed.saturating_add(1);
    }
    if result.is_err() && !held.is_empty() {
        // 补放残留按下：外层借用已结束，可重进句柄；补放失败只记日志，不翻转结论
        let release: anyhow::Result<()> = crate::features::output::with_enigo(|enigo| {
            use enigo::{Direction, Keyboard};
            for key in held {
                let _ = enigo.key(key, Direction::Release);
            }
            Ok(())
        });
        if let Err(err) = release {
            log::warn!("failed to release held keys after replay failure: {err:#}");
        }
    }
    result?;
    Ok(ReplayReport {
        executed,
        output: None,
    })
}

/// 回放指令；移动端无此能力，直接返回错误
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn replay_directive(_app: &tauri::AppHandle, _id: &str) -> anyhow::Result<ReplayReport> {
    Err(anyhow::anyhow!(
        "directive replay is not supported on mobile"
    ))
}
