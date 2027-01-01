/// The commands of `commands::register`. Listing them makes Tauri refuse each
/// one unless a capability allows it; see capabilities/settings.json.
const COMMANDS: &[&str] = &[
    "get_settings",
    "open_config_folder",
    "close_settings_window",
    "save_settings",
    "suspend_hotkeys",
    "resume_hotkeys",
    "set_profile_key",
    "remove_profile_key",
    "test_connection",
    "list_packs",
    "list_pack_languages",
    "list_instructions",
    "read_instruction",
    "save_instruction",
    "create_instruction",
    "rename_instruction",
    "delete_instruction",
    "select_instruction",
    "reset_default_instruction",
    "list_languages",
    "choose_language",
    "download_status",
    "cancel_download",
    "remove_language_pack",
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to run the Tauri build script");
}
