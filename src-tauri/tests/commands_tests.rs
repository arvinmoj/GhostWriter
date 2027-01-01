//! The commands as the page calls them, over Tauri's IPC on the mock runtime.

use ghostwriter_lib::commands;
use ghostwriter_lib::settings::Ctx;
use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tempfile::TempDir;

const SECRET: &str = "sk-SECRET-123";

#[test]
fn every_documented_command_answers_and_none_returns_the_key() {
    let root = TempDir::new().unwrap();
    let app = commands::register(mock_builder())
        .manage(Ctx::new(
            root.path().to_path_buf(),
            vec![root.path().join("models")],
        ))
        .build(mock_context(noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "settings", Default::default())
        .build()
        .unwrap();

    let mut replies = Vec::new();
    let mut call = |cmd: &str, args: Value| -> Result<Value, Value> {
        let request = InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        let reply =
            get_ipc_response(&webview, request).map(|body| body.deserialize::<Value>().unwrap());
        replies.push(format!("{cmd}: {reply:?}"));
        reply
    };

    let mut view = call("get_settings", json!({})).unwrap();
    let id = view["active_profile"].as_str().unwrap().to_string();
    let with_key = call("set_profile_key", json!({"profile_id": id, "key": SECRET})).unwrap();
    assert_eq!(with_key["profiles"][0]["has_key"], true);

    view["profiles"][0]["api_base_url"] = json!("http://127.0.0.1:1/v1");
    call("save_settings", json!({"settings": view})).unwrap();
    let error = call(
        "test_connection",
        json!({"profile": view["profiles"][0], "key": null, "proxy_url": null}),
    )
    .unwrap_err();
    assert_eq!(error["code"], "connection", "{error}");

    assert_eq!(call("list_packs", json!({})).unwrap(), json!([]));
    let error = call("list_pack_languages", json!({"model": "en-fa"})).unwrap_err();
    assert!(error["fields"].is_array(), "{error}");

    call("create_instruction", json!({"name": "a", "content": "x"})).unwrap();
    call("list_instructions", json!({})).unwrap();
    call("save_instruction", json!({"name": "a.md", "content": "y"})).unwrap();
    let read = call("read_instruction", json!({"name": "a.md"})).unwrap();
    assert_eq!(read["content"], "y");
    call("rename_instruction", json!({"from": "a.md", "to": "b"})).unwrap();
    call("reset_default_instruction", json!({})).unwrap();
    call("select_instruction", json!({"name": "default.md"})).unwrap();
    call("save_instruction", json!({"name": null, "content": "z"})).unwrap();
    call("delete_instruction", json!({"name": "b.md"})).unwrap();
    let removed = call("remove_profile_key", json!({"profile_id": id})).unwrap();
    assert_eq!(removed["profiles"][0]["has_key"], false);

    // No hotkeys run here, so there is nothing to suspend.
    let suspended = call("suspend_hotkeys", json!({})).unwrap();
    assert_eq!(suspended, json!({"lease_ms": 0}));
    call("resume_hotkeys", json!({})).unwrap();

    let stored = ghostwriter_lib::config::encrypt_api_key(SECRET).unwrap();
    for reply in replies {
        assert!(
            !reply.contains(SECRET) && !reply.contains(&stored),
            "{reply}"
        );
    }
}

#[test]
fn the_language_commands_answer_and_take_only_names() {
    let root = TempDir::new().unwrap();
    let app = commands::register(mock_builder())
        .manage(Ctx::new(
            root.path().to_path_buf(),
            vec![root.path().join("models")],
        ))
        .build(mock_context(noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "settings", Default::default())
        .build()
        .unwrap();
    let call = |cmd: &str, args: Value| -> Result<Value, Value> {
        let request = InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        get_ipc_response(&webview, request).map(|body| body.deserialize::<Value>().unwrap())
    };

    if !cfg!(feature = "dictation") {
        for (cmd, args) in [
            ("list_languages", json!({})),
            ("choose_language", json!({"language": "fr"})),
            ("download_status", json!({})),
            ("cancel_download", json!({})),
            ("remove_language_pack", json!({"pack": "fr-de"})),
        ] {
            assert_eq!(call(cmd, args).unwrap_err()["code"], "unavailable", "{cmd}");
        }
        return;
    }
    let list = call("list_languages", json!({})).unwrap();
    assert_eq!(list["languages"].as_array().unwrap().len(), 94);
    let error = call(
        "choose_language",
        json!({"language": "https://example.com/x.tzf.gz"}),
    )
    .unwrap_err();
    assert_eq!(error["fields"][0]["field"], "language", "{error}");
    assert_eq!(call("download_status", json!({})).unwrap()["state"], "idle");
    assert_eq!(call("cancel_download", json!({})).unwrap()["state"], "idle");
    let error = call("remove_language_pack", json!({"pack": "../x"})).unwrap_err();
    assert_eq!(error["fields"][0]["field"], "pack", "{error}");
}
