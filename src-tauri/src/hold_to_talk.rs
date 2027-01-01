//! Dictation hotkey: hold to record, release to insert what was said.

use crate::dictation::Engine;
use crate::hotkey::{Busy, PROCESSING};
use crate::{audio, insert, notify, tray};
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Registers the dictation hotkey. Each press records with the engine that
/// `engine` holds then.
pub(crate) fn register(
    app: &AppHandle,
    shortcut: Shortcut,
    engine: Arc<Mutex<Option<Arc<Engine>>>>,
) -> Result<(), String> {
    let talk = HoldToTalk::new(&PROCESSING);
    app.global_shortcut()
        .on_shortcut(shortcut, move |app, _shortcut, event| match event.state {
            ShortcutState::Pressed => {
                let current = engine.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let Some(engine) = current else {
                    return;
                };
                let app = app.clone();
                talk.pressed(move |released| {
                    if let Err(e) = dictate(&app, &engine, released) {
                        let (title, body) = notify::classify(&e);
                        notify::error(&app, title, &body);
                    }
                });
            }
            ShortcutState::Released => talk.released(),
        })
        .map_err(|e| e.to_string())
}

/// Records until `released`, then inserts what was said, if anything.
fn dictate(app: &AppHandle, engine: &Engine, released: mpsc::Receiver<()>) -> Result<(), String> {
    let recording = audio::start().map_err(|e| e.to_string())?;
    let mark = tray::RecordingMark::show(app);
    // An error would mean that the hotkey is gone; stop then too.
    let _ = released.recv();
    let samples = recording.stop();
    drop(mark);
    let samples = samples.map_err(|e| e.to_string())?;
    let text = engine.transcribe(&samples).map_err(|e| e.to_string())?;
    if text.is_empty() {
        log::info!("Nothing to insert");
        return Ok(());
    }
    insert::insert(&text)?;
    log::info!("Dictated text inserted");
    Ok(())
}

/// Turns hotkey events into recordings: one per hold, however often the events
/// repeat, and none while `busy` is taken.
struct HoldToTalk {
    busy: &'static AtomicBool,
    hold: Mutex<Hold>,
}

#[derive(Default)]
struct Hold {
    down: bool,
    release: Option<mpsc::Sender<()>>,
}

impl HoldToTalk {
    fn new(busy: &'static AtomicBool) -> Self {
        Self {
            busy,
            hold: Mutex::default(),
        }
    }

    /// Runs `record` on its own thread, unless busy. It receives a message
    /// when the key is released.
    fn pressed(&self, record: impl FnOnce(mpsc::Receiver<()>) + Send + 'static) {
        let mut hold = self.lock();
        if hold.down {
            return;
        }
        hold.down = true;
        let Some(busy) = Busy::acquire(self.busy) else {
            log::info!("Dictation ignored: GhostWriter is busy");
            return;
        };
        let (release, released) = mpsc::channel();
        hold.release = Some(release);
        std::thread::spawn(move || {
            let _busy = busy;
            record(released);
        });
    }

    fn released(&self) {
        let mut hold = self.lock();
        hold.down = false;
        if let Some(release) = hold.release.take() {
            // Fails if the recording has already ended with an error.
            let _ = release.send(());
        }
    }

    fn lock(&self) -> MutexGuard<'_, Hold> {
        self.hold.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    const SOON: Duration = Duration::from_secs(5);

    fn hold_to_talk() -> HoldToTalk {
        HoldToTalk::new(Box::leak(Box::new(AtomicBool::new(false))))
    }

    fn wait_until_free(talk: &HoldToTalk) {
        let started = Instant::now();
        while talk.busy.load(Ordering::SeqCst) {
            assert!(started.elapsed() < SOON, "still busy");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Presses; the recording reports "start", then "stop" on release.
    fn press(talk: &HoldToTalk, log: &mpsc::Sender<&'static str>) {
        let log = log.clone();
        talk.pressed(move |released| {
            log.send("start").unwrap();
            released.recv_timeout(SOON).unwrap();
            log.send("stop").unwrap();
        });
    }

    #[test]
    fn repeated_events_make_one_recording_per_hold() {
        let talk = hold_to_talk();
        let (log, events) = mpsc::channel();
        for _ in 0..2 {
            talk.released();
            for _ in 0..20 {
                press(&talk, &log);
            }
            assert_eq!(events.recv_timeout(SOON), Ok("start"));
            assert!(events.recv_timeout(Duration::from_millis(50)).is_err());
            for _ in 0..3 {
                talk.released();
            }
            assert_eq!(events.recv_timeout(SOON), Ok("stop"));
            wait_until_free(&talk);
        }
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn a_release_that_comes_before_the_recording_starts_still_stops_it() {
        let talk = hold_to_talk();
        let (log, events) = mpsc::channel();
        press(&talk, &log);
        talk.released();
        assert_eq!(events.recv_timeout(SOON), Ok("start"));
        assert_eq!(events.recv_timeout(SOON), Ok("stop"));
    }

    #[test]
    fn a_press_while_busy_is_ignored_for_the_whole_hold() {
        let talk = hold_to_talk();
        let (log, events) = mpsc::channel();
        let other = Busy::acquire(talk.busy).unwrap();
        press(&talk, &log);
        drop(other);
        // Auto-repeat of the ignored press.
        press(&talk, &log);
        assert!(events.recv_timeout(Duration::from_millis(50)).is_err());
        talk.released();
        press(&talk, &log);
        assert_eq!(events.recv_timeout(SOON), Ok("start"));
        talk.released();
    }

    #[test]
    fn a_panic_leaves_dictation_usable() {
        let talk = hold_to_talk();
        let (log, events) = mpsc::channel();
        talk.pressed(|_| panic!("expected by this test"));
        wait_until_free(&talk);
        talk.released();
        press(&talk, &log);
        assert_eq!(events.recv_timeout(SOON), Ok("start"));
        talk.released();
    }
}
