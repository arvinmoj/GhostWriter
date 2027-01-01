//! What the settings window may call, judged by the app's own configuration and
//! capabilities (not the mock context's empty ones).

use ghostwriter_lib::commands;
use ghostwriter_lib::settings::Ctx;
use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, MockRuntime, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{WebviewWindow, WebviewWindowBuilder};
use tempfile::TempDir;

/// Every command of docs/settings-ui-api.md.
const COMMANDS: &[&str] = &[
    "get_settings",
    "open_config_folder",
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
    "close_settings_window", // This one destroys the window; call it last.
];

fn app(root: &TempDir) -> tauri::App<MockRuntime> {
    commands::register(mock_builder())
        .manage(Ctx::new(
            root.path().to_path_buf(),
            vec![root.path().join("models")],
        ))
        .build(tauri::generate_context!(test = true))
        .unwrap()
}

fn window(app: &tauri::App<MockRuntime>, label: &str) -> WebviewWindow<MockRuntime> {
    WebviewWindowBuilder::new(app, label, Default::default())
        .build()
        .unwrap()
}

/// The reply, or Tauri's refusal. No arguments are sent.
fn call(webview: &WebviewWindow<MockRuntime>, cmd: &str) -> Result<(), Value> {
    let url = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    let request = InvokeRequest {
        cmd: cmd.into(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: url.parse().unwrap(),
        body: InvokeBody::Json(json!({})),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    get_ipc_response(webview, request).map(|_| ())
}

/// Tauri refuses with "… not allowed …"; a command that ran says anything else.
fn refused(reply: &Result<(), Value>) -> bool {
    matches!(reply, Err(Value::String(text)) if text.contains("not allowed"))
}

#[test]
fn the_settings_window_may_call_every_settings_command() {
    let root = TempDir::new().unwrap();
    let app = app(&root);
    let settings = window(&app, "settings");
    for cmd in COMMANDS {
        let reply = call(&settings, cmd);
        assert!(!refused(&reply), "{cmd}: {reply:?}");
    }
}

#[test]
fn the_settings_window_may_call_nothing_else() {
    let root = TempDir::new().unwrap();
    let app = app(&root);
    let settings = window(&app, "settings");
    for cmd in [
        "plugin:app|version",
        "plugin:event|listen",
        "plugin:window|close",
        "plugin:webview|create_webview_window",
        "plugin:opener|open_url",
        "plugin:dialog|message",
        "plugin:notification|notify",
        "plugin:global-shortcut|unregister_all",
    ] {
        let reply = call(&settings, cmd);
        assert!(refused(&reply), "{cmd}: {reply:?}");
    }
}

#[test]
fn another_window_may_call_no_settings_command() {
    let root = TempDir::new().unwrap();
    let app = app(&root);
    let other = window(&app, "main");
    for cmd in COMMANDS {
        let reply = call(&other, cmd);
        assert!(refused(&reply), "{cmd}: {reply:?}");
    }
}
