//! Puts dictated text at the cursor of the focused app.
//!
//! On Linux the text is pasted, not typed: with an input method such as IBus
//! running (GNOME always runs it), GTK 3 apps receive fast synthetic Persian
//! keystrokes out of order. Ctrl+V does nothing useful in terminals, so the
//! paste is Shift+Insert, which takes the clipboard in most apps and the
//! primary selection in terminals; both are set, then restored.

use enigo::{Enigo, Keyboard, Settings};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// How long the user may keep the hotkey's modifiers down after the key.
const MODIFIERS_TIMEOUT: Duration = Duration::from_secs(5);

/// Inserts `text`, or leaves it on the clipboard and says so in the error.
/// Blocks until the hotkey's modifiers are up.
pub(crate) fn insert(text: &str) -> Result<(), String> {
    let up = modifiers().and_then(|down| wait_until_up(down, MODIFIERS_TIMEOUT));
    let inserted = match up {
        Ok(true) => send(text),
        Ok(false) => Err("Ctrl, Shift, Alt or Super is still held down".to_string()),
        Err(e) => Err(e),
    };
    inserted.map_err(|e| {
        let kept = match crate::clipboard::write_clipboard(text) {
            Ok(()) => " It is on the clipboard.",
            Err(_) => "",
        };
        format!("Dictated text not inserted: {e}.{kept}")
    })
}

/// Polls `down` until it is false. Returns false if that took over `timeout`.
fn wait_until_up(
    mut down: impl FnMut() -> Result<bool, String>,
    timeout: Duration,
) -> Result<bool, String> {
    let started = Instant::now();
    while down()? {
        if started.elapsed() >= timeout {
            return Ok(false);
        }
        sleep(Duration::from_millis(10));
    }
    Ok(true)
}

/// Tells whether a modifier key that would change a keystroke is down.
#[cfg(target_os = "linux")]
fn modifiers() -> Result<impl FnMut() -> Result<bool, String>, String> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, KeyButMask};

    let (connection, screen) =
        x11rb::connect(None).map_err(|e| format!("cannot reach the X server: {e}"))?;
    let root = connection.setup().roots[screen].root;
    // Not Caps Lock and Num Lock (Lock, Mod2), which stay on.
    let held = KeyButMask::SHIFT
        | KeyButMask::CONTROL
        | KeyButMask::MOD1
        | KeyButMask::MOD4
        | KeyButMask::MOD5;
    Ok(move || {
        let pointer = connection
            .query_pointer(root)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        Ok(u16::from(pointer.mask) & u16::from(held) != 0)
    })
}

#[cfg(target_os = "macos")]
fn modifiers() -> Result<impl FnMut() -> Result<bool, String>, String> {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceFlagsState(state: i32) -> u64;
    }
    const HID_SYSTEM_STATE: i32 = 1;
    // Shift, Control, Option and Command.
    const HELD: u64 = 0x2_0000 | 0x4_0000 | 0x8_0000 | 0x10_0000;
    // SAFETY: takes and returns plain integers.
    Ok(|| Ok(unsafe { CGEventSourceFlagsState(HID_SYSTEM_STATE) } & HELD != 0))
}

#[cfg(target_os = "windows")]
fn modifiers() -> Result<impl FnMut() -> Result<bool, String>, String> {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
    }
    // Shift, Control, Alt, left and right Windows key. Negative means down.
    const HELD: [i32; 5] = [0x10, 0x11, 0x12, 0x5B, 0x5C];
    // SAFETY: takes and returns plain integers.
    Ok(|| Ok(HELD.iter().any(|&key| unsafe { GetAsyncKeyState(key) } < 0)))
}

fn enigo() -> Result<Enigo, String> {
    Enigo::new(&Settings::default()).map_err(|e| e.to_string())
}

/// macOS and Windows accept Unicode text as input events.
#[cfg(not(target_os = "linux"))]
fn send(text: &str) -> Result<(), String> {
    enigo()?.text(text).map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
fn send(text: &str) -> Result<(), String> {
    use enigo::{Direction, Key};

    let mut enigo = enigo()?;
    let saved = Selections::save()?;
    Selections::set(text)?;
    // On an error, dropping `enigo` releases Shift.
    enigo
        .key(Key::Shift, Direction::Press)
        .and_then(|()| enigo.key(Key::Insert, Direction::Click))
        .and_then(|()| enigo.key(Key::Shift, Direction::Release))
        .map_err(|e| e.to_string())?;
    // The app asks for the text when it handles the keystroke.
    sleep(Duration::from_millis(500));
    if let Err(e) = saved.restore() {
        log::warn!("Could not restore the clipboard: {}", e);
    }
    Ok(())
}

/// What the clipboard and the primary selection held before a paste.
#[cfg(target_os = "linux")]
struct Selections {
    clipboard: Content,
    primary: Option<String>,
}

#[cfg(target_os = "linux")]
enum Content {
    Text(String),
    Html(String, String),
    Image(arboard::ImageData<'static>),
    /// Nothing, or a format that cannot be restored.
    Other,
}

#[cfg(target_os = "linux")]
impl Selections {
    fn save() -> Result<Self, String> {
        use arboard::{GetExtLinux, LinuxClipboardKind::Primary};

        crate::clipboard::with(|c| {
            let clipboard = match c.get_text() {
                Ok(text) => match c.get().html() {
                    Ok(html) => Content::Html(html, text),
                    Err(_) => Content::Text(text),
                },
                Err(_) => c.get_image().map_or(Content::Other, Content::Image),
            };
            let primary = c.get().clipboard(Primary).text().ok();
            Ok(Self { clipboard, primary })
        })
    }

    fn set(text: &str) -> Result<(), String> {
        use arboard::{LinuxClipboardKind::Primary, SetExtLinux};

        crate::clipboard::with(|c| {
            c.set().exclude_from_history().text(text)?;
            c.set().clipboard(Primary).text(text)
        })
    }

    fn restore(self) -> Result<(), String> {
        use arboard::{ClearExtLinux, LinuxClipboardKind::Primary, SetExtLinux};

        crate::clipboard::with(|c| {
            match self.clipboard {
                Content::Text(text) => c.set_text(text)?,
                Content::Html(html, text) => c.set_html(html, Some(text))?,
                Content::Image(image) => c.set_image(image)?,
                Content::Other => c.clear()?,
            }
            match self.primary {
                Some(text) => c.set().clipboard(Primary).text(text),
                None => c.clear_with().clipboard(Primary),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_ends_once_the_modifiers_are_up() {
        let mut polls = 0;
        let down = || {
            polls += 1;
            Ok(polls < 4)
        };
        assert_eq!(wait_until_up(down, Duration::from_secs(5)), Ok(true));
        assert_eq!(polls, 4);
    }

    #[test]
    fn waiting_gives_up_on_modifiers_that_stay_down() {
        let timeout = Duration::from_millis(30);
        assert_eq!(wait_until_up(|| Ok(true), timeout), Ok(false));
    }

    #[test]
    fn an_unknown_modifier_state_is_an_error() {
        let down = || Err("no display".to_string());
        assert!(wait_until_up(down, Duration::from_secs(5)).is_err());
    }

    /// Run by `scripts/test-dictation-e2e.sh`, which checks what arrives.
    #[test]
    #[ignore = "needs scripts/test-dictation-e2e.sh"]
    fn insert_on_the_private_display() {
        let private = std::env::var("GHOSTWRITER_E2E_DISPLAY").ok();
        assert!(
            private.is_some() && private == std::env::var("DISPLAY").ok(),
            "run scripts/test-dictation-e2e.sh"
        );
        insert(&std::env::var("GHOSTWRITER_E2E_TEXT").unwrap()).unwrap();
        // This process owns the restored clipboard; keep it for the script.
        sleep(Duration::from_millis(700));
    }
}
