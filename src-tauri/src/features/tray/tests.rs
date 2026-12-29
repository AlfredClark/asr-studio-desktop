use super::actions::*;
use super::cache::*;
use super::menu::*;
use super::*;
use crate::cores::config::ShortcutOutput;
use crate::features::asr::ServiceState;
use crate::features::audio::AudioDevice;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use super::*;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn device(id: &str, name: &str, is_default: bool) -> AudioDevice {
    AudioDevice {
        id: id.to_owned(),
        name: name.to_owned(),
        is_default,
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[test]
fn tray_state_event_name_is_stable() {
    // 前端 `service.svelte.ts` 硬编码同一字面量，改名需两端同步
    assert_eq!(TRAY_STATE_CHANGED_EVENT, "asr:tray-state-changed");
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[test]
fn menu_ids_parse_to_actions() {
    assert_eq!(
        parse_menu_action("tray-service-toggle"),
        Some(MenuAction::ServiceToggle)
    );
    assert_eq!(
        parse_menu_action("tray-model:sense-voice-int8"),
        Some(MenuAction::Model("sense-voice-int8".to_owned()))
    );
    // 设备名允许含冒号，前缀只切第一个冒号且保留完整 id
    assert_eq!(
        parse_menu_action("tray-device:USB Mic: Stereo"),
        Some(MenuAction::Device("USB Mic: Stereo".to_owned()))
    );
    assert_eq!(
        parse_menu_action("tray-output:ime"),
        Some(MenuAction::Output(ShortcutOutput::Ime))
    );
    assert_eq!(
        parse_menu_action("tray-output:clipboard"),
        Some(MenuAction::Output(ShortcutOutput::Clipboard))
    );
    assert_eq!(
        parse_menu_action("tray-output:paste"),
        Some(MenuAction::Output(ShortcutOutput::Paste))
    );
    assert_eq!(parse_menu_action("tray-output:unknown"), None);
    assert_eq!(parse_menu_action("tray-model:"), None);
    assert_eq!(parse_menu_action("tray-device:"), None);
    assert_eq!(parse_menu_action("tray-toggle"), None);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[test]
fn selected_model_falls_back_to_first_ready() {
    let models = vec![
        ModelChoice {
            id: "a".to_owned(),
            display_name: "Model A".to_owned(),
        },
        ModelChoice {
            id: "b".to_owned(),
            display_name: "Model B".to_owned(),
        },
    ];
    assert_eq!(
        resolve_selected_model("  b  ", &models),
        Some("b".to_owned())
    );
    assert_eq!(
        resolve_selected_model("missing", &models),
        Some("a".to_owned())
    );
    assert_eq!(resolve_selected_model("", &models), Some("a".to_owned()));
    assert_eq!(resolve_selected_model("a", &[]), None);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[test]
fn selected_device_prefers_configured_then_system_default() {
    let devices = vec![
        device("Mic", "Mic", false),
        device("default", "System default", true),
    ];
    assert_eq!(
        resolve_selected_device("Mic", &devices),
        Some("Mic".to_owned())
    );
    assert_eq!(
        resolve_selected_device("missing", &devices),
        Some("default".to_owned())
    );
    let physical_default = vec![device("A", "A", false), device("B", "B", true)];
    assert_eq!(
        resolve_selected_device("", &physical_default),
        Some("B".to_owned())
    );
    let only_first = vec![device("C", "C", false)];
    assert_eq!(
        resolve_selected_device("", &only_first),
        Some("C".to_owned())
    );
    assert_eq!(resolve_selected_device("", &[]), None);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[test]
fn menu_text_escapes_ampersand() {
    assert_eq!(escape_menu_text("Mic & Line"), "Mic && Line");
    assert_eq!(escape_menu_text("Mic"), "Mic");
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn menu_model(
    models: &[(&str, &str)],
    devices: &[(&str, &str)],
    selected_model: &str,
    selected_device: &str,
    recording: bool,
) -> TrayMenuModel {
    TrayMenuModel {
        models: models
            .iter()
            .map(|(id, name)| ModelChoice {
                id: (*id).to_owned(),
                display_name: (*name).to_owned(),
            })
            .collect(),
        devices: devices
            .iter()
            .map(|(id, name)| device(id, name, false))
            .collect(),
        selected_model: Some(selected_model.to_owned()),
        selected_device: Some(selected_device.to_owned()),
        status: ServiceState::Stopped,
        recording,
        busy: false,
        shortcut_output: ShortcutOutput::Clipboard,
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[test]
fn tray_structure_replaces_only_on_model_or_device_id_list_changes() {
    let base = menu_model(
        &[("m1", "Model A"), ("m2", "Model B")],
        &[("d1", "Mic A"), ("d2", "Mic B")],
        "m1",
        "d1",
        false,
    );
    let base_structure = TrayMenuStructure::from_model(&base);
    assert_eq!(
        decide_tray_refresh(None, &base_structure),
        TrayRefreshMode::Replace
    );

    // 文案、选中、启用、录音、输出方式等状态变化不改结构 → InPlace
    let mut state_changed = menu_model(
        &[("m1", "Renamed A"), ("m2", "Renamed B")],
        &[("d1", "Renamed Mic"), ("d2", "Other Mic")],
        "m2",
        "d2",
        true,
    );
    state_changed.status = ServiceState::Running;
    state_changed.busy = true;
    state_changed.shortcut_output = ShortcutOutput::Paste;
    let state_structure = TrayMenuStructure::from_model(&state_changed);
    assert_eq!(base_structure, state_structure);
    assert_eq!(
        decide_tray_refresh(Some(&base_structure), &state_structure),
        TrayRefreshMode::InPlace
    );

    // 模型 / 设备 id 集合或顺序变化 → Replace
    let reordered_models = menu_model(
        &[("m2", "Model B"), ("m1", "Model A")],
        &[("d1", "Mic A"), ("d2", "Mic B")],
        "m1",
        "d1",
        false,
    );
    assert_eq!(
        decide_tray_refresh(
            Some(&base_structure),
            &TrayMenuStructure::from_model(&reordered_models)
        ),
        TrayRefreshMode::Replace
    );
    let added_model = menu_model(
        &[("m1", "Model A"), ("m2", "Model B"), ("m3", "Model C")],
        &[("d1", "Mic A"), ("d2", "Mic B")],
        "m1",
        "d1",
        false,
    );
    assert_eq!(
        decide_tray_refresh(
            Some(&base_structure),
            &TrayMenuStructure::from_model(&added_model)
        ),
        TrayRefreshMode::Replace
    );
    let removed_device = menu_model(
        &[("m1", "Model A"), ("m2", "Model B")],
        &[("d2", "Mic B")],
        "m1",
        "d1",
        false,
    );
    assert_eq!(
        decide_tray_refresh(
            Some(&base_structure),
            &TrayMenuStructure::from_model(&removed_device)
        ),
        TrayRefreshMode::Replace
    );
    let reordered_devices = menu_model(
        &[("m1", "Model A"), ("m2", "Model B")],
        &[("d2", "Mic B"), ("d1", "Mic A")],
        "m1",
        "d1",
        false,
    );
    assert_eq!(
        decide_tray_refresh(
            Some(&base_structure),
            &TrayMenuStructure::from_model(&reordered_devices)
        ),
        TrayRefreshMode::Replace
    );
}
