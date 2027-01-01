//! Saving through `Ctx` while hotkeys are running. The system shortcuts are
//! faked; see scripts/test-hotkeys-e2e.sh for the real ones.

use ghostwriter_lib::config::Settings;
use ghostwriter_lib::live::{Keys, Live, Role, Speech};
use ghostwriter_lib::settings::{Ctx, SettingsUpdate};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri_plugin_global_shortcut::Shortcut;
use tempfile::TempDir;

/// The registered shortcuts; "alt+t" belongs to another app.
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<HashSet<String>>>);

impl Fake {
    fn registered(&self) -> Vec<String> {
        let mut all: Vec<_> = self.0.lock().unwrap().iter().cloned().collect();
        all.sort();
        all
    }
}

fn name(text: &str) -> String {
    text.parse::<Shortcut>().unwrap().to_string()
}

impl Keys for Fake {
    fn register(&mut self, _role: Role, shortcut: Shortcut) -> Result<(), String> {
        let shortcut = shortcut.to_string();
        if shortcut == name("alt+t") || !self.0.lock().unwrap().insert(shortcut) {
            return Err("HotKey already registered".into());
        }
        Ok(())
    }
    fn unregister(&mut self, shortcut: Shortcut) -> Result<(), String> {
        self.0.lock().unwrap().remove(&shortcut.to_string());
        Ok(())
    }
}

impl Speech for Fake {
    fn start(&mut self, _model: &str, _language: &str) {}
    fn stop(&mut self) {}
}

struct Fixture {
    root: TempDir,
    ctx: Ctx,
    keys: Fake,
    busy: &'static AtomicBool,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let dir = root.path().join("ghostwriter");
        fs::create_dir_all(&dir).unwrap();
        let config = json!({
            "model": "m",
            "instruction_file": dir.join("default.md"),
            "hotkey": {"modifiers": ["ctrl"], "key": "r"},
            "proxy_url": null,
            "api_base_url": null,
            "first_run": false
        });
        fs::write(dir.join("config.json"), config.to_string()).unwrap();
        let keys = Fake::default();
        let busy: &'static AtomicBool = Box::leak(Box::default());
        let live = Live::new(Box::new(keys.clone()), Box::new(keys.clone()), busy)
            .with_timing(Duration::from_secs(5), Duration::from_millis(300));
        let settings: Settings = serde_json::from_value(config).unwrap();
        assert!(live.start(&settings).is_empty());
        let mut ctx = Ctx::new(dir, vec![root.path().join("models")]);
        ctx.live = Some(Arc::new(live));
        Self {
            root,
            ctx,
            keys,
            busy,
        }
    }

    fn file(&self) -> String {
        fs::read_to_string(self.root.path().join("ghostwriter/config.json")).unwrap()
    }

    /// What the page sends after changing the rewrite hotkey to alt+`key`.
    fn update(&self, key: &str) -> SettingsUpdate {
        let mut view: Value = serde_json::to_value(self.ctx.view()).unwrap();
        view["hotkey"] = json!({"modifiers": ["alt"], "key": key});
        serde_json::from_value(view).unwrap()
    }
}

#[test]
fn a_saved_hotkey_works_at_once() {
    let f = Fixture::new();
    f.ctx.save(f.update("g")).unwrap();
    assert_eq!(f.keys.registered(), [name("alt+g")]);
    assert!(!f.busy.load(Ordering::SeqCst));
}

#[test]
fn a_taken_hotkey_is_a_field_error_and_nothing_is_written() {
    let f = Fixture::new();
    let before = f.file();
    let error = f.ctx.save(f.update("t")).unwrap_err();
    assert_eq!(error.code, "validation");
    assert_eq!(error.fields.len(), 1);
    assert_eq!(error.fields[0].field, "hotkey");
    let message = &error.fields[0].message;
    assert!(
        message.contains("alt+t") && message.contains("another app"),
        "{message}"
    );
    assert_eq!(f.file(), before);
    assert_eq!(f.keys.registered(), [name("ctrl+r")]);
}

#[test]
fn a_rejected_save_leaves_the_hotkeys_alone() {
    let f = Fixture::new();
    let mut update = f.update("g");
    update.proxy_url = Some("nonsense".into());
    f.ctx.save(update).unwrap_err();
    assert_eq!(f.keys.registered(), [name("ctrl+r")]);
}

#[cfg(unix)]
#[test]
fn a_failed_write_brings_the_old_hotkey_back() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let update = f.update("g");
    let dir = f.root.path().join("ghostwriter");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
    let result = f.ctx.save(update);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(result.unwrap_err().code, "io");
    assert_eq!(f.keys.registered(), [name("ctrl+r")]);
}

#[test]
fn a_save_during_a_rewrite_or_recording_applies_after_it() {
    let f = Fixture::new();
    let before = f.file();
    f.busy.store(true, Ordering::SeqCst);
    let (ctx, update) = (f.ctx.clone(), f.update("g"));
    let (done, saved) = mpsc::channel();
    std::thread::spawn(move || done.send(ctx.save(update).map(drop)).unwrap());
    assert!(saved.recv_timeout(Duration::from_millis(60)).is_err());
    assert_eq!(f.file(), before);
    assert_eq!(f.keys.registered(), [name("ctrl+r")]);
    // The work ends.
    f.busy.store(false, Ordering::SeqCst);
    saved.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    assert_eq!(f.keys.registered(), [name("alt+g")]);
}

#[test]
fn saves_apply_in_the_order_they_were_made() {
    let f = Fixture::new();
    let unchanged = serde_json::to_value(f.ctx.view()).unwrap();
    let unchanged: SettingsUpdate = serde_json::from_value(unchanged).unwrap();
    f.busy.store(true, Ordering::SeqCst);
    let save = |update| {
        let ctx = f.ctx.clone();
        std::thread::spawn(move || ctx.save(update).map(drop))
    };
    let first = save(f.update("g"));
    std::thread::sleep(Duration::from_millis(50));
    let second = save(unchanged);
    std::thread::sleep(Duration::from_millis(50));
    f.busy.store(false, Ordering::SeqCst);
    first.join().unwrap().unwrap();
    second.join().unwrap().unwrap();
    assert_eq!(f.keys.registered(), [name("ctrl+r")]);
}

#[test]
fn a_save_that_cannot_wait_any_longer_changes_nothing() {
    let f = Fixture::new();
    let before = f.file();
    f.busy.store(true, Ordering::SeqCst);
    let error = f.ctx.save(f.update("g")).unwrap_err();
    assert_eq!(error.code, "busy");
    assert_eq!(f.file(), before);
    assert!(f.busy.load(Ordering::SeqCst), "it released another's flag");
}
