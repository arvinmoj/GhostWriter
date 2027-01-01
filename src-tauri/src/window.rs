//! The settings window: made when first asked for, gone when closed. The app
//! lives in the tray, with or without it.

use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent};

/// How long the page may take to answer a close request.
const ANSWER_TIME: Duration = Duration::from_secs(3);

/// Also named by capabilities/settings.json and `live::on_window_event`.
pub const LABEL: &str = "settings";

/// Makes two quick requests create one window.
static OPENING: Mutex<()> = Mutex::new(());

/// Opens the settings window, or brings the open one to the front.
///
/// Call it off the main thread: on Windows, creating a window inside an event
/// handler deadlocks.
pub fn open<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let _one = OPENING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(window) = app.get_webview_window(LABEL) {
        window.unminimize()?;
        window.show()?;
        // On macOS this also activates the app, which an Accessory app needs.
        return window.set_focus();
    }
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("GhostWriter Settings")
        .inner_size(820.0, 600.0)
        .min_inner_size(560.0, 420.0)
        .center()
        .focused(true)
        .build()?;
    // Creating a window may not activate a macOS Accessory app; this does.
    window.set_focus()
}

/// Give the page a chance to keep its unsaved draft before a native close.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != LABEL {
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        if let Some(webview) = window.get_webview_window(LABEL) {
            let (sender, answer) = mpsc::channel();
            if webview
                .eval_with_callback(
                    // Closing before the settings script loads cannot lose a draft.
                    "if (window.dispatchEvent(new Event('ghostwriter-close-requested', {cancelable: true}))) { window.__TAURI_INTERNALS__.invoke('close_settings_window'); } true",
                    move |result| {
                        let _ = sender.send(result);
                    },
                )
                .is_ok()
            {
                api.prevent_close();
                // A page that crashed or hangs never answers, or answers with
                // nothing. Its window must still close.
                thread::spawn(move || {
                    let alive = answer.recv_timeout(ANSWER_TIME);
                    if !alive.is_ok_and(|result| !result.is_empty()) {
                        log::warn!("The settings page does not respond; closing its window");
                        let _ = webview.destroy();
                    }
                });
            }
        }
    }
}

/// Whether an exit request with this code must be refused. There is no code
/// when the last window closes, only when something asks the app to exit.
pub fn keeps_running(code: Option<i32>) -> bool {
    code.is_none()
}
