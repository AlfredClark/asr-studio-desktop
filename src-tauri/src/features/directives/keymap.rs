//! 前端键标识到 enigo 按键的平台映射表。

/// 键标识到 enigo 按键的映射：与前端按键注册表一一对应；未知或本平台不支持返回 `None`。
///
/// enigo 的 `Key` 变体按平台裁剪：字母 / 数字 / `OEM*` 标点只在 Windows 存在，
/// `PrintScr` 等只在 Windows 与 Unix（非 macOS）存在，
/// 非 Windows 经 `Unicode` 注入（与粘贴通道同口径，修饰键组合有效）；
/// 修饰键就近归并（`LWin/RWin → Meta`，`RMenu → Alt`），无归并目标（如 `Apps`）直接不支持；
/// 小键盘回车（enigo 无专有变体）归并到主回车，`ScrollLock` 在 Windows 下归并到 `Scroll`。
/// 纯函数，可单测（单测跑在本机平台，只断言本平台口径）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn enigo_key(id: &str) -> Option<enigo::Key> {
    enigo_key_common(id).or_else(|| enigo_key_platform(id))
}

/// 移动端无映射（回放直接拒绝）
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn enigo_key(_id: &str) -> Option<enigo::Key> {
    None
}

/// 全平台直映：无 cfg 门控的变体
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn enigo_key_common(id: &str) -> Option<enigo::Key> {
    use enigo::Key as K;
    Some(match id {
        "Escape" => K::Escape,
        "F1" => K::F1,
        "F2" => K::F2,
        "F3" => K::F3,
        "F4" => K::F4,
        "F5" => K::F5,
        "F6" => K::F6,
        "F7" => K::F7,
        "F8" => K::F8,
        "F9" => K::F9,
        "F10" => K::F10,
        "F11" => K::F11,
        "F12" => K::F12,
        "Backspace" => K::Backspace,
        "Tab" => K::Tab,
        "CapsLock" => K::CapsLock,
        // 小键盘回车：enigo 无专有变体，与主回车同效，全平台可回放
        "Return" | "NumpadEnter" => K::Return,
        "Space" => K::Space,
        "Delete" => K::Delete,
        "Home" => K::Home,
        "End" => K::End,
        "PageUp" => K::PageUp,
        "PageDown" => K::PageDown,
        "LeftArrow" => K::LeftArrow,
        "RightArrow" => K::RightArrow,
        "UpArrow" => K::UpArrow,
        "DownArrow" => K::DownArrow,
        "Numpad0" => K::Numpad0,
        "Numpad1" => K::Numpad1,
        "Numpad2" => K::Numpad2,
        "Numpad3" => K::Numpad3,
        "Numpad4" => K::Numpad4,
        "Numpad5" => K::Numpad5,
        "Numpad6" => K::Numpad6,
        "Numpad7" => K::Numpad7,
        "Numpad8" => K::Numpad8,
        "Numpad9" => K::Numpad9,
        "Add" => K::Add,
        "Subtract" => K::Subtract,
        "Multiply" => K::Multiply,
        "Divide" => K::Divide,
        "Decimal" => K::Decimal,
        "Control" => K::Control,
        "Shift" => K::Shift,
        "Alt" => K::Alt,
        "Meta" | "Super" => K::Meta,
        "LControl" => K::LControl,
        "RControl" => K::RControl,
        "LShift" => K::LShift,
        "RShift" => K::RShift,
        _ => return None,
    })
}

/// Windows 全量直映（含字母数字与 `OEM` 标点，以及 `PrintScr` 等 Windows 专有键）
#[cfg(target_os = "windows")]
pub fn enigo_key_platform(id: &str) -> Option<enigo::Key> {
    use enigo::Key as K;
    Some(match id {
        "PrintScr" => K::PrintScr,
        "Num0" => K::Num0,
        "Num1" => K::Num1,
        "Num2" => K::Num2,
        "Num3" => K::Num3,
        "Num4" => K::Num4,
        "Num5" => K::Num5,
        "Num6" => K::Num6,
        "Num7" => K::Num7,
        "Num8" => K::Num8,
        "Num9" => K::Num9,
        "A" => K::A,
        "B" => K::B,
        "C" => K::C,
        "D" => K::D,
        "E" => K::E,
        "F" => K::F,
        "G" => K::G,
        "H" => K::H,
        "I" => K::I,
        "J" => K::J,
        "K" => K::K,
        "L" => K::L,
        "M" => K::M,
        "N" => K::N,
        "O" => K::O,
        "P" => K::P,
        "Q" => K::Q,
        "R" => K::R,
        "S" => K::S,
        "T" => K::T,
        "U" => K::U,
        "V" => K::V,
        "W" => K::W,
        "X" => K::X,
        "Y" => K::Y,
        "Z" => K::Z,
        "OEM3" => K::OEM3,
        "OEMMinus" => K::OEMMinus,
        "OEMPlus" => K::OEMPlus,
        "OEM4" => K::OEM4,
        "OEM6" => K::OEM6,
        "OEM5" => K::OEM5,
        "OEM1" => K::OEM1,
        "OEM7" => K::OEM7,
        "OEMComma" => K::OEMComma,
        "OEMPeriod" => K::OEMPeriod,
        "OEM2" => K::OEM2,
        "Insert" => K::Insert,
        "Numlock" => K::Numlock,
        "Pause" => K::Pause,
        // `ScrollLock`：enigo 在 Windows 下只有 `Scroll` 变体，归并至此
        "ScrollLock" => K::Scroll,
        "LMenu" => K::LMenu,
        "LWin" => K::LWin,
        "RWin" => K::RWin,
        "RMenu" => K::RMenu,
        "Apps" => K::Apps,
        _ => return None,
    })
}

/// Unix（非 macOS）：字母数字标点走 `Unicode`（小写键位 + 录制的 Shift 还原大小写）；
/// 修饰键归并；`PrintScr` 等直映；无归并目标返回 `None`
#[cfg(all(unix, not(target_os = "macos")))]
pub fn enigo_key_platform(id: &str) -> Option<enigo::Key> {
    use enigo::Key as K;
    Some(match id {
        "PrintScr" => K::PrintScr,
        "Insert" => K::Insert,
        "Numlock" => K::Numlock,
        "Pause" => K::Pause,
        "LMenu" => K::LMenu,
        "ScrollLock" => K::ScrollLock,
        "LWin" | "RWin" => K::Meta,
        "RMenu" => K::Alt,
        "Num0" => K::Unicode('0'),
        "Num1" => K::Unicode('1'),
        "Num2" => K::Unicode('2'),
        "Num3" => K::Unicode('3'),
        "Num4" => K::Unicode('4'),
        "Num5" => K::Unicode('5'),
        "Num6" => K::Unicode('6'),
        "Num7" => K::Unicode('7'),
        "Num8" => K::Unicode('8'),
        "Num9" => K::Unicode('9'),
        "A" => K::Unicode('a'),
        "B" => K::Unicode('b'),
        "C" => K::Unicode('c'),
        "D" => K::Unicode('d'),
        "E" => K::Unicode('e'),
        "F" => K::Unicode('f'),
        "G" => K::Unicode('g'),
        "H" => K::Unicode('h'),
        "I" => K::Unicode('i'),
        "J" => K::Unicode('j'),
        "K" => K::Unicode('k'),
        "L" => K::Unicode('l'),
        "M" => K::Unicode('m'),
        "N" => K::Unicode('n'),
        "O" => K::Unicode('o'),
        "P" => K::Unicode('p'),
        "Q" => K::Unicode('q'),
        "R" => K::Unicode('r'),
        "S" => K::Unicode('s'),
        "T" => K::Unicode('t'),
        "U" => K::Unicode('u'),
        "V" => K::Unicode('v'),
        "W" => K::Unicode('w'),
        "X" => K::Unicode('x'),
        "Y" => K::Unicode('y'),
        "Z" => K::Unicode('z'),
        "OEM3" => K::Unicode('`'),
        "OEMMinus" => K::Unicode('-'),
        "OEMPlus" => K::Unicode('='),
        "OEM4" => K::Unicode('['),
        "OEM6" => K::Unicode(']'),
        "OEM5" => K::Unicode('\\'),
        "OEM1" => K::Unicode(';'),
        "OEM7" => K::Unicode('\''),
        "OEMComma" => K::Unicode(','),
        "OEMPeriod" => K::Unicode('.'),
        "OEM2" => K::Unicode('/'),
        _ => return None,
    })
}

/// macOS：字母数字标点走 `Unicode`；修饰键归并；其余返回 `None`
/// （`PrintScr` / `Insert` 等在 macOS 无 enigo 变体；macOS 的 `Unicode` + 修饰键组合未经真机验证，触发回放以 Linux / Windows 为准）
#[cfg(target_os = "macos")]
pub fn enigo_key_platform(id: &str) -> Option<enigo::Key> {
    use enigo::Key as K;
    Some(match id {
        "LWin" | "RWin" => K::Meta,
        "LMenu" | "RMenu" => K::Alt,
        "Num0" => K::Unicode('0'),
        "Num1" => K::Unicode('1'),
        "Num2" => K::Unicode('2'),
        "Num3" => K::Unicode('3'),
        "Num4" => K::Unicode('4'),
        "Num5" => K::Unicode('5'),
        "Num6" => K::Unicode('6'),
        "Num7" => K::Unicode('7'),
        "Num8" => K::Unicode('8'),
        "Num9" => K::Unicode('9'),
        "A" => K::Unicode('a'),
        "B" => K::Unicode('b'),
        "C" => K::Unicode('c'),
        "D" => K::Unicode('d'),
        "E" => K::Unicode('e'),
        "F" => K::Unicode('f'),
        "G" => K::Unicode('g'),
        "H" => K::Unicode('h'),
        "I" => K::Unicode('i'),
        "J" => K::Unicode('j'),
        "K" => K::Unicode('k'),
        "L" => K::Unicode('l'),
        "M" => K::Unicode('m'),
        "N" => K::Unicode('n'),
        "O" => K::Unicode('o'),
        "P" => K::Unicode('p'),
        "Q" => K::Unicode('q'),
        "R" => K::Unicode('r'),
        "S" => K::Unicode('s'),
        "T" => K::Unicode('t'),
        "U" => K::Unicode('u'),
        "V" => K::Unicode('v'),
        "W" => K::Unicode('w'),
        "X" => K::Unicode('x'),
        "Y" => K::Unicode('y'),
        "Z" => K::Unicode('z'),
        "OEM3" => K::Unicode('`'),
        "OEMMinus" => K::Unicode('-'),
        "OEMPlus" => K::Unicode('='),
        "OEM4" => K::Unicode('['),
        "OEM6" => K::Unicode(']'),
        "OEM5" => K::Unicode('\\'),
        "OEM1" => K::Unicode(';'),
        "OEM7" => K::Unicode('\''),
        "OEMComma" => K::Unicode(','),
        "OEMPeriod" => K::Unicode('.'),
        "OEM2" => K::Unicode('/'),
        _ => return None,
    })
}
