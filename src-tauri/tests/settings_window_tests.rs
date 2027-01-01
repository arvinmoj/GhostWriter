//! The settings window on the mock runtime. Focus, closing and quitting need a
//! real window system: see scripts/test-settings-window-e2e.sh.

use ghostwriter_lib::window;
use tauri::test::{mock_builder, MockRuntime};
use tauri::Manager;

fn app() -> tauri::App<MockRuntime> {
    mock_builder()
        .build(tauri::generate_context!(test = true))
        .unwrap()
}

#[test]
fn opening_creates_the_one_settings_window() {
    let app = app();
    assert!(app.webview_windows().is_empty(), "none at startup");

    window::open(app.handle()).unwrap();
    window::open(app.handle()).unwrap();

    let labels: Vec<String> = app.webview_windows().into_keys().collect();
    assert_eq!(labels, ["settings"]);
}

#[test]
fn only_quit_ends_the_app() {
    // Tauri gives no code when the last window closed, and one for `exit`.
    assert!(window::keeps_running(None));
    assert!(!window::keeps_running(Some(0)));
}

#[test]
fn the_page_may_load_only_its_own_files_and_talk_only_to_the_app() {
    let app = app();
    let config = app.config();
    assert!(!config.app.with_global_tauri);
    let csp = config.app.security.csp.as_ref().unwrap().to_string();
    for directive in [
        "default-src 'none'",
        "script-src 'self'",
        "style-src 'self'",
        "connect-src ipc: http://ipc.localhost",
    ] {
        assert!(csp.contains(directive), "{directive}: {csp}");
    }
    for loose in ["unsafe", "*", "https:", "data:"] {
        assert!(!csp.contains(loose), "{loose}: {csp}");
    }
}
