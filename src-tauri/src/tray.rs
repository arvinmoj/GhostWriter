use std::sync::Mutex;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, Manager,
};
use tauri_plugin_opener::OpenerExt;

#[cfg(test)]
mod tests {
    #[test]
    fn test_module_compiles() {
        // Compile verification — tray requires a running Tauri app
        assert!(true);
    }

    #[test]
    fn the_tooltip_names_the_hotkey_that_works() {
        assert_eq!(
            super::tooltip_text(Some("ctrl+shift+r")),
            "GhostWriter - Press Ctrl+Shift+R to transform text"
        );
        assert_eq!(super::tooltip_text(None), "GhostWriter - no rewrite hotkey");
    }

    #[cfg(feature = "dictation")]
    #[test]
    fn the_recording_icon_has_a_red_dot_in_its_lower_right_corner_only() {
        let white = tauri::image::Image::new_owned(vec![255; 32 * 16 * 4], 32, 16);
        let icon = super::with_red_dot(&white);
        assert_eq!((icon.width(), icon.height()), (32, 16));
        let pixel = |x: usize, y: usize| &icon.rgba()[(y * 32 + x) * 4..][..4];
        assert_eq!(pixel(27, 11), [230, 30, 30, 255]);
        assert_eq!(pixel(0, 0), [255; 4]);
        assert_eq!(pixel(15, 15), [255; 4]);
    }
}

/// `icon` with a dot half its height across, shown while recording.
#[cfg(feature = "dictation")]
fn with_red_dot(icon: &Image<'_>) -> Image<'static> {
    let (width, height) = (icon.width(), icon.height());
    let radius = height as f32 / 4.0;
    let (cx, cy) = (width as f32 - radius, height as f32 - radius);
    let mut rgba = icon.rgba().to_vec();
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i as u32 % width, i as u32 / width);
        if (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) <= radius {
            *pixel = [230, 30, 30, 255];
        }
    }
    Image::new_owned(rgba, width, height)
}

/// Marks the tray icon while the microphone is on; dropping it restores the
/// icon. Linux trays have no tooltip, so the icon changes as well.
#[cfg(feature = "dictation")]
pub(crate) struct RecordingMark(tauri::tray::TrayIcon);

#[cfg(feature = "dictation")]
impl RecordingMark {
    /// `None` if there is no tray.
    pub(crate) fn show(app: &tauri::AppHandle) -> Option<Self> {
        let mark = Self(app.try_state::<tauri::tray::TrayIcon>()?.inner().clone());
        mark.set("GhostWriter - Recording", |icon| with_red_dot(&icon));
        Some(mark)
    }

    fn set(&self, tooltip: &str, change: impl FnOnce(Image<'static>) -> Image<'static>) {
        let result = Image::from_bytes(ICON)
            .and_then(|icon| self.0.set_icon(Some(change(icon))))
            .and_then(|()| self.0.set_tooltip(Some(tooltip)));
        if let Err(e) = result {
            log::warn!("Could not update the tray icon: {}", e);
        }
    }
}

#[cfg(feature = "dictation")]
impl Drop for RecordingMark {
    fn drop(&mut self) {
        self.set(&current_tooltip(), |icon| icon);
    }
}

const ICON: &[u8] = include_bytes!("../icons/icon.png");
/// The rewrite hotkey that works, as `live` last reported it.
static HOTKEY: Mutex<Option<String>> = Mutex::new(None);

fn tooltip_text(hotkey: Option<&str>) -> String {
    let Some(hotkey) = hotkey else {
        return "GhostWriter - no rewrite hotkey".to_string();
    };
    let keys: Vec<String> = hotkey
        .split('+')
        .map(|key| {
            let mut chars = key.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        })
        .collect();
    format!("GhostWriter - Press {} to transform text", keys.join("+"))
}

fn current_tooltip() -> String {
    tooltip_text(HOTKEY.lock().unwrap_or_else(|e| e.into_inner()).as_deref())
}

/// Puts the hotkey in the tooltip.
pub(crate) fn show_hotkey(app: &tauri::AppHandle, hotkey: Option<&str>) {
    *HOTKEY.lock().unwrap_or_else(|e| e.into_inner()) = hotkey.map(str::to_string);
    if let Some(tray) = app.try_state::<tauri::tray::TrayIcon>() {
        if let Err(e) = tray.set_tooltip(Some(current_tooltip())) {
            log::warn!("Could not update the tray tooltip: {}", e);
        }
    }
}

pub fn create_tray(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let quit = MenuItem::with_id(app, "quit", "Quit GhostWriter", true, None::<&str>)?;
    let about = MenuItem::with_id(app, "about", "About GhostWriter", true, None::<&str>)?;
    let separator = MenuItem::with_id(app, "sep", "─────────────", false, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&settings, &about, &separator, &quit])?;

    let icon = Image::from_bytes(ICON)?;
    log::info!("Loaded tray icon successfully, size: {} bytes", ICON.len());

    let tray = TrayIconBuilder::new()
        .icon(icon)
        .menu(&menu)
        .tooltip(current_tooltip())
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "quit" => {
                log::info!("Quit requested from tray");
                app.exit(0);
            }
            "settings" => {
                let app = app.clone();
                // Not in this handler: see `window::open`.
                std::thread::spawn(move || {
                    if let Err(e) = crate::window::open(&app) {
                        log::error!("Could not open the settings window: {}", e);
                    }
                });
            }
            "about" => {
                log::info!("About clicked");
                let app = app.clone();
                std::thread::spawn(move || {
                    use tauri_plugin_dialog::DialogExt;
                    let body = crate::about::dialog_body();
                    let result = app
                        .dialog()
                        .message(&body)
                        .title(crate::about::DIALOG_TITLE)
                        .kind(tauri_plugin_dialog::MessageDialogKind::Info)
                        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(
                            crate::about::OPEN_REPO_BUTTON.to_string(),
                            crate::about::OK_BUTTON.to_string(),
                        ))
                        .blocking_show();
                    if result {
                        if let Err(e) = app.opener().open_url(crate::about::REPO_URL, None::<&str>)
                        {
                            log::warn!("Failed to open repo URL: {}", e);
                        }
                    }
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|_tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                log::info!("Tray icon left-clicked");
            }
        })
        .build(app)?;

    app.manage(tray);

    log::info!("System tray created");
    Ok(())
}
