//! The hotkeys and dictation engine that are running, and how saved settings
//! replace them without a restart.
//!
//! Registration waits for the main thread. So neither a hotkey handler nor any
//! other code on that thread may take the lock in `Live` once the app runs.

use crate::config::{self, Settings};
use crate::hotkey::{Busy, PROCESSING};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Window, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

/// How long hotkeys stay suspended unless the page asks again.
const LEASE: Duration = Duration::from_secs(10);
/// Longer than the longest recording and its transcription.
const WAIT: Duration = Duration::from_secs(6 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Rewrite,
    Dictation,
}

const ROLES: [Role; 2] = [Role::Rewrite, Role::Dictation];

/// The global shortcuts of the system.
pub trait Keys: Send {
    fn register(&mut self, role: Role, shortcut: Shortcut) -> Result<(), String>;
    fn unregister(&mut self, shortcut: Shortcut) -> Result<(), String>;
    /// The rewrite hotkey that now works, for the tray.
    fn rewrite_changed(&mut self, _hotkey: Option<&str>) {}
    /// A problem that no command can return.
    fn report(&mut self, _failure: &Failure) {}
}

/// The dictation engine.
pub trait Speech: Send {
    fn start(&mut self, model: &str, language: &str);
    fn stop(&mut self);
}

#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub role: Role,
    pub hotkey: String,
    pub reason: String,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let role = match self.role {
            Role::Rewrite => "rewriting",
            Role::Dictation => "dictation",
        };
        write!(
            f,
            "Could not register {} for {role}: {}",
            self.hotkey, self.reason
        )
    }
}

fn reason(error: &str) -> String {
    if error.contains("already registered") {
        "another app already uses it".to_string()
    } else {
        error.to_string()
    }
}

/// `shortcut` as people write it, such as "ctrl+r".
fn label(shortcut: Shortcut) -> String {
    let text = shortcut
        .to_string()
        .to_lowercase()
        .replace("control", "ctrl");
    #[cfg(target_os = "macos")]
    let text = text.replace("super", "cmd");
    let (modifiers, key) = text.split_at(text.rfind('+').map_or(0, |i| i + 1));
    let key = key
        .strip_prefix("key")
        .or_else(|| key.strip_prefix("digit"))
        .unwrap_or(key);
    format!("{modifiers}{key}")
}

/// Whether a window event of the settings window ends hotkey recording.
pub fn ends_recording(event: &WindowEvent) -> bool {
    matches!(event, WindowEvent::Focused(false) | WindowEvent::Destroyed)
}

/// Recording a hotkey ends when the settings window loses focus or goes away.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != "settings" || !ends_recording(event) {
        return;
    }
    if let Some(live) = window.try_state::<Arc<Live>>() {
        // Not on this thread: registration waits for it.
        let live = live.inner().clone();
        thread::spawn(move || {
            // A failure is logged and shown by `resume` itself.
            let _ = live.resume();
        });
    }
}

/// Title and body for a problem that no command can return.
fn notification(failure: &Failure) -> (&'static str, String) {
    let Failure { hotkey, reason, .. } = failure;
    let (title, off) = match failure.role {
        Role::Rewrite => ("GhostWriter hotkey error", "Rewriting has no hotkey"),
        Role::Dictation => ("Dictation error", "Dictation is off"),
    };
    (
        title,
        format!(
            "{off}: could not register {hotkey} ({reason}). Choose another shortcut in the settings or config.json."
        ),
    )
}

#[cfg(feature = "dictation")]
type SharedEngine = Arc<Mutex<Option<Arc<crate::dictation::Engine>>>>;

/// The shortcuts, tray and notifications of the running app.
struct AppKeys {
    app: AppHandle,
    #[cfg(feature = "dictation")]
    engine: SharedEngine,
}

impl Keys for AppKeys {
    fn register(&mut self, role: Role, shortcut: Shortcut) -> Result<(), String> {
        match role {
            Role::Rewrite => crate::hotkey::register(&self.app, shortcut),
            #[cfg(feature = "dictation")]
            Role::Dictation => {
                crate::hold_to_talk::register(&self.app, shortcut, self.engine.clone())
            }
            #[cfg(not(feature = "dictation"))]
            Role::Dictation => Err("dictation is not included in this build".into()),
        }
    }

    fn unregister(&mut self, shortcut: Shortcut) -> Result<(), String> {
        let shortcuts = self.app.global_shortcut();
        shortcuts.unregister(shortcut).map_err(|e| e.to_string())?;
        // global-hotkey 0.8 queues its X11 ungrab without sending it, so the
        // key would stay taken. A second unregister sends the first one.
        #[cfg(target_os = "linux")]
        let _ = shortcuts.unregister(shortcut);
        Ok(())
    }

    fn rewrite_changed(&mut self, hotkey: Option<&str>) {
        crate::tray::show_hotkey(&self.app, hotkey);
    }

    fn report(&mut self, failure: &Failure) {
        let (title, body) = notification(failure);
        crate::notify::error(&self.app, title, &body);
    }
}

#[cfg(not(feature = "dictation"))]
struct NoSpeech;

#[cfg(not(feature = "dictation"))]
impl Speech for NoSpeech {
    fn start(&mut self, _model: &str, _language: &str) {}
    fn stop(&mut self) {}
}

/// The running app's hotkeys and engine; nothing is registered until `start`.
pub fn for_app(app: &AppHandle) -> Live {
    #[cfg(feature = "dictation")]
    {
        let engine = SharedEngine::default();
        let bundled = app.path().resource_dir().ok().map(|d| d.join("models"));
        let speech = EngineSlot::new(engine.clone(), move |model, language| {
            let dirs = crate::dictation::model_dirs(bundled.clone());
            crate::dictation::Engine::start(model, language, dirs)
        });
        let keys = AppKeys {
            app: app.clone(),
            engine,
        };
        Live::new(Box::new(keys), Box::new(speech), &PROCESSING)
    }
    #[cfg(not(feature = "dictation"))]
    {
        let keys = AppKeys { app: app.clone() };
        Live::new(Box::new(keys), Box::new(NoSpeech), &PROCESSING)
    }
}

/// Makes an engine for a model and a language.
type MakeEngine<E> = Box<dyn Fn(&str, &str) -> E + Send>;

/// Holds the engine for the dictation handler, which reads it at each press.
pub struct EngineSlot<E> {
    current: Arc<Mutex<Option<Arc<E>>>>,
    make: MakeEngine<E>,
}

impl<E: Send + Sync> EngineSlot<E> {
    pub fn new(
        current: Arc<Mutex<Option<Arc<E>>>>,
        make: impl Fn(&str, &str) -> E + Send + 'static,
    ) -> Self {
        Self {
            current,
            make: Box::new(make),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Arc<E>>> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl<E: Send + Sync> Speech for EngineSlot<E> {
    fn start(&mut self, model: &str, language: &str) {
        // The old engine is dropped first; its thread then frees the models.
        self.stop();
        let engine = (self.make)(model, language);
        *self.lock() = Some(Arc::new(engine));
    }

    fn stop(&mut self) {
        let old = self.lock().take();
        drop(old);
    }
}

/// What the settings ask to have running.
#[derive(Debug, Default, Clone, PartialEq)]
struct Wanted {
    /// Indexed by `Role`.
    hotkeys: [Option<Shortcut>; 2],
    /// Model and language.
    engine: Option<(String, String)>,
}

impl Wanted {
    fn of(settings: &Settings) -> Self {
        let rewrite = config::parse_shortcut(&settings.hotkey).ok();
        let dictation = &settings.dictation;
        let talk = cfg!(feature = "dictation") && config::dictation_usable(settings);
        Self {
            hotkeys: [
                rewrite,
                config::parse_shortcut(&dictation.hotkey)
                    .ok()
                    .filter(|_| talk),
            ],
            engine: talk.then(|| (dictation.model.clone(), dictation.language.clone())),
        }
    }
}

struct State {
    keys: Box<dyn Keys>,
    speech: Box<dyn Speech>,
    wanted: Wanted,
    /// The hotkeys that work; while suspended, those to bring back.
    bound: [Option<Shortcut>; 2],
    /// The model and language of the running engine.
    engine: Option<(String, String)>,
    suspended: bool,
    /// The rewrite hotkey last shown in the tray.
    shown: Option<Option<String>>,
    /// Counts suspensions, so that an old lease cannot end a new one.
    lease: u64,
}

impl State {
    fn register(&mut self, role: Role, shortcut: Shortcut) -> Result<(), Failure> {
        self.keys.register(role, shortcut).map_err(|e| Failure {
            role,
            hotkey: label(shortcut),
            reason: reason(&e),
        })?;
        log::info!("{role:?} hotkey registered: {shortcut}");
        Ok(())
    }

    fn unregister(&mut self, shortcut: Shortcut) {
        if let Err(e) = self.keys.unregister(shortcut) {
            log::warn!("Could not unregister {shortcut}: {e}");
        }
    }

    fn announce(&mut self) {
        let hotkey = self.bound[Role::Rewrite as usize].map(label);
        if self.shown.as_ref() != Some(&hotkey) {
            self.keys.rewrite_changed(hotkey.as_deref());
            self.shown = Some(hotkey);
        }
    }

    fn resume(&mut self) -> Result<(), Vec<Failure>> {
        if !std::mem::take(&mut self.suspended) {
            return Ok(());
        }
        let mut failures = Vec::new();
        for role in ROLES {
            let Some(shortcut) = self.bound[role as usize] else {
                continue;
            };
            if let Err(failure) = self.register(role, shortcut) {
                log::error!("{failure}");
                self.keys.report(&failure);
                self.bound[role as usize] = None;
                failures.push(failure);
            }
        }
        self.announce();
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures)
        }
    }

    /// Moves the hotkeys to `next`. All that change are released first, so
    /// that two of them can trade places. Returns the changes that failed; a
    /// failure to register one of `broken`, which did not work before either,
    /// does not count.
    fn rebind(
        &mut self,
        next: [Option<Shortcut>; 2],
        broken: [Option<Shortcut>; 2],
    ) -> Vec<Failure> {
        let moving = ROLES.map(|r| self.bound[r as usize] != next[r as usize]);
        for i in 0..2 {
            if moving[i] {
                if let Some(old) = self.bound[i].take() {
                    self.unregister(old);
                }
            }
        }
        let mut failures = Vec::new();
        for role in ROLES {
            let i = role as usize;
            let Some(shortcut) = next[i].filter(|_| moving[i]) else {
                continue;
            };
            match self.register(role, shortcut) {
                Ok(()) => self.bound[i] = Some(shortcut),
                // One that was already broken does not block other changes.
                Err(failure) if broken[i] == next[i] => log::warn!("{failure}"),
                Err(failure) => failures.push(failure),
            }
        }
        failures
    }

    /// Moves the hotkeys back to ones that worked. Losing one is reported.
    fn rebind_back(&mut self, bound: [Option<Shortcut>; 2]) {
        for failure in self.rebind(bound, [None; 2]) {
            log::error!("{failure}");
            self.keys.report(&failure);
        }
    }

    /// Loads the wanted engine, or none while its hotkey does not work.
    fn sync_engine(&mut self) {
        let engine = self
            .wanted
            .engine
            .clone()
            .filter(|_| self.bound[Role::Dictation as usize].is_some());
        if self.engine == engine {
            return;
        }
        match &engine {
            Some((model, language)) => self.speech.start(model, language),
            None => self.speech.stop(),
        }
        self.engine = engine;
    }
}

/// What `restore` needs to undo an `apply`.
pub struct Snapshot {
    wanted: Wanted,
    bound: [Option<Shortcut>; 2],
}

pub struct Live {
    state: Mutex<State>,
    busy: &'static AtomicBool,
    lease: Duration,
    wait: Duration,
}

impl std::fmt::Debug for Live {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Live")
    }
}

impl Live {
    /// `busy` is held by the work that hotkeys start.
    pub fn new(keys: Box<dyn Keys>, speech: Box<dyn Speech>, busy: &'static AtomicBool) -> Self {
        Self {
            state: Mutex::new(State {
                keys,
                speech,
                wanted: Wanted::default(),
                bound: [None; 2],
                engine: None,
                suspended: false,
                shown: None,
                lease: 0,
            }),
            busy,
            lease: LEASE,
            wait: WAIT,
        }
    }

    pub fn with_timing(mut self, lease: Duration, wait: Duration) -> Self {
        (self.lease, self.wait) = (lease, wait);
        self
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Registers what it can at startup and reports the rest.
    pub fn start(&self, settings: &Settings) -> Vec<Failure> {
        let wanted = Wanted::of(settings);
        let mut state = self.lock();
        let mut failures = state.rebind(wanted.hotkeys, [None; 2]);
        if let Err(e) = config::parse_shortcut(&settings.hotkey) {
            failures.push(Failure {
                role: Role::Rewrite,
                hotkey: crate::hotkey::hotkey_config_to_shortcut(&settings.hotkey),
                reason: e,
            });
        }
        for failure in &failures {
            log::error!("{failure}");
            state.keys.report(failure);
        }
        state.wanted = wanted;
        state.sync_engine();
        state.announce();
        failures
    }

    /// If `next` changes what is running, waits for the work in progress and
    /// keeps new work from starting while the result is held.
    pub(crate) fn wait_until_idle(&self, next: &Settings) -> Result<Option<Busy>, String> {
        if self.lock().wanted == Wanted::of(next) {
            return Ok(None);
        }
        let started = Instant::now();
        loop {
            if let Some(busy) = Busy::acquire(self.busy) {
                return Ok(Some(busy));
            }
            if started.elapsed() >= self.wait {
                return Err("GhostWriter is still busy; save again when it has finished".into());
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Makes `next` take effect. If a changed hotkey cannot be registered,
    /// everything stays as it was.
    pub fn apply(&self, next: &Settings) -> Result<Snapshot, Vec<Failure>> {
        let wanted = Wanted::of(next);
        let mut state = self.lock();
        // Saving ends hotkey recording.
        let _ = state.resume();
        let before = Snapshot {
            wanted: state.wanted.clone(),
            bound: state.bound,
        };
        let failures = state.rebind(wanted.hotkeys, before.wanted.hotkeys);
        if !failures.is_empty() {
            state.rebind_back(before.bound);
            state.announce();
            return Err(failures);
        }
        state.wanted = wanted;
        state.sync_engine();
        state.announce();
        Ok(before)
    }

    /// Like `wait_until_idle` for a new pack or language, but never waits.
    pub(crate) fn idle_for_engine(&self, next: &Settings) -> Result<Option<Busy>, String> {
        let engine = Wanted::of(next).engine;
        if engine.is_none() && self.lock().wanted.engine.is_none() {
            return Ok(None);
        }
        Busy::acquire(self.busy)
            .map(Some)
            .ok_or_else(|| "GhostWriter is busy with a recording or a rewrite".into())
    }

    /// Loads the pack and language of `next`, also if they are the ones
    /// running: that load may have failed. Hotkeys are left alone, so this
    /// does not end hotkey recording.
    pub(crate) fn load_engine(&self, next: &Settings) {
        let mut state = self.lock();
        state.wanted.engine = Wanted::of(next).engine;
        if state.wanted.engine.is_some() {
            state.engine = None;
        }
        state.sync_engine();
    }

    pub fn restore(&self, snapshot: Snapshot) {
        let mut state = self.lock();
        state.rebind_back(snapshot.bound);
        state.wanted = snapshot.wanted;
        state.sync_engine();
        state.announce();
    }

    /// Releases the hotkeys so that the page can record one. They come back
    /// after the returned time unless this is called again.
    pub fn suspend(self: &Arc<Self>) -> Result<Duration, String> {
        let mut state = self.lock();
        if !state.suspended {
            // Releasing the key of a recording would never stop it.
            let _busy = Busy::acquire(self.busy)
                .ok_or("GhostWriter is busy; try again when it has finished")?;
            for shortcut in state.bound.into_iter().flatten() {
                state.unregister(shortcut);
            }
            state.suspended = true;
        }
        state.lease += 1;
        let (lease, duration, live) = (state.lease, self.lease, Arc::downgrade(self));
        thread::spawn(move || {
            thread::sleep(duration);
            let Some(live) = live.upgrade() else {
                return;
            };
            let mut state = live.lock();
            if state.lease == lease && state.suspended {
                log::warn!("Hotkey recording timed out; hotkeys resumed");
                let _ = state.resume();
            }
        });
        Ok(self.lease)
    }

    pub fn resume(&self) -> Result<(), Vec<Failure>> {
        self.lock().resume()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DictationConfig, HotkeyConfig};
    use std::collections::{HashMap, HashSet};
    use std::sync::atomic::Ordering;
    use std::sync::Weak;
    use std::thread;
    use std::time::Instant;

    #[derive(Default)]
    struct World {
        registered: HashMap<Shortcut, Role>,
        taken: HashSet<Shortcut>,
        ops: Vec<String>,
        engine: Vec<String>,
        tooltip: Option<String>,
        reports: Vec<Failure>,
        grabbed_on_release: Option<Shortcut>,
    }

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<World>>);

    impl Fake {
        fn world(&self) -> std::sync::MutexGuard<'_, World> {
            self.0.lock().unwrap()
        }
        fn take(&self, hotkey: &str) {
            self.world().taken.insert(hotkey.parse().unwrap());
        }
        fn release(&self, hotkey: &str) {
            self.world().taken.remove(&hotkey.parse().unwrap());
        }
        fn role(&self, hotkey: &str) -> Option<Role> {
            self.world()
                .registered
                .get(&hotkey.parse().unwrap())
                .copied()
        }
        fn count(&self) -> usize {
            self.world().registered.len()
        }
        fn clear_log(&self) {
            let mut w = self.world();
            w.ops.clear();
            w.engine.clear();
        }
    }

    impl Keys for Fake {
        fn register(&mut self, role: Role, shortcut: Shortcut) -> Result<(), String> {
            let mut w = self.world();
            w.ops.push(format!("+{shortcut}"));
            if w.taken.contains(&shortcut) || w.registered.contains_key(&shortcut) {
                return Err("HotKey already registered: HotKey { .. }".into());
            }
            w.registered.insert(shortcut, role);
            Ok(())
        }
        fn unregister(&mut self, shortcut: Shortcut) -> Result<(), String> {
            let mut w = self.world();
            w.ops.push(format!("-{shortcut}"));
            w.registered.remove(&shortcut);
            if w.grabbed_on_release == Some(shortcut) {
                w.taken.insert(shortcut);
            }
            Ok(())
        }
        fn rewrite_changed(&mut self, hotkey: Option<&str>) {
            let mut w = self.world();
            w.ops.push("tooltip".into());
            w.tooltip = hotkey.map(str::to_string);
        }
        fn report(&mut self, failure: &Failure) {
            self.world().reports.push(failure.clone());
        }
    }

    impl Speech for Fake {
        fn start(&mut self, model: &str, language: &str) {
            self.world()
                .engine
                .push(format!("start {model} {language}"));
        }
        fn stop(&mut self) {
            self.world().engine.push("stop".into());
        }
    }

    fn key(text: &str) -> HotkeyConfig {
        let mut parts: Vec<String> = text.split('+').map(str::to_string).collect();
        let key = parts.pop().unwrap();
        HotkeyConfig {
            modifiers: parts,
            key,
        }
    }

    fn settings(rewrite: &str, dictation: Option<(&str, &str)>) -> Settings {
        Settings {
            hotkey: key(rewrite),
            dictation: match dictation {
                Some((hotkey, language)) => DictationConfig {
                    enabled: true,
                    hotkey: key(hotkey),
                    language: language.into(),
                    ..DictationConfig::default()
                },
                None => DictationConfig::default(),
            },
            ..Settings::default()
        }
    }

    fn running(initial: &Settings) -> (Fake, Arc<Live>, &'static AtomicBool) {
        let fake = Fake::default();
        let busy: &'static AtomicBool = Box::leak(Box::default());
        let live = Live::new(Box::new(fake.clone()), Box::new(fake.clone()), busy)
            .with_timing(Duration::from_millis(150), Duration::from_millis(200));
        assert_eq!(live.start(initial), []);
        fake.clear_log();
        (fake, Arc::new(live), busy)
    }

    fn eventually(condition: impl Fn() -> bool) -> bool {
        let started = Instant::now();
        while !condition() && started.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(5));
        }
        condition()
    }

    const DICTATION: bool = cfg!(feature = "dictation");

    #[test]
    fn start_registers_the_hotkeys_and_reports_each_failure_alone() {
        let fake = Fake::default();
        fake.take("ctrl+r");
        let busy: &'static AtomicBool = Box::leak(Box::default());
        let live = Live::new(Box::new(fake.clone()), Box::new(fake.clone()), busy);
        let failures = live.start(&settings("ctrl+r", Some(("ctrl+space", "auto"))));
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].role, Role::Rewrite);
        assert_eq!(failures[0].hotkey, "ctrl+r");
        assert_eq!(failures[0].reason, "another app already uses it");
        assert_eq!(fake.world().tooltip, None);
        if DICTATION {
            assert_eq!(fake.role("ctrl+space"), Some(Role::Dictation));
            assert_eq!(fake.world().engine, ["start en-fa auto"]);
        }
    }

    #[test]
    fn a_new_rewrite_hotkey_replaces_the_old_one() {
        let old = settings("ctrl+r", None);
        let (fake, live, _) = running(&old);
        live.apply(&settings("alt+g", None)).map(drop).unwrap();
        assert_eq!(fake.role("alt+g"), Some(Role::Rewrite));
        assert_eq!(fake.count(), 1);
        assert_eq!(fake.world().tooltip.as_deref(), Some("alt+g"));
    }

    #[cfg(feature = "dictation")]
    #[test]
    fn dictation_follows_enabled_hotkey_and_language() {
        let off = settings("ctrl+r", None);
        let (fake, live, _) = running(&off);
        let on = settings("ctrl+r", Some(("ctrl+space", "auto")));
        live.apply(&on).map(drop).unwrap();
        assert_eq!(fake.role("ctrl+space"), Some(Role::Dictation));
        assert_eq!(fake.world().engine, ["start en-fa auto"]);

        fake.clear_log();
        let farsi = settings("ctrl+r", Some(("ctrl+space", "fa")));
        live.apply(&farsi).map(drop).unwrap();
        assert_eq!(fake.world().engine, ["start en-fa fa"]);
        assert!(fake.world().ops.is_empty(), "{:?}", fake.world().ops);

        let mut other = farsi.clone();
        other.dictation.model = "fa".into();
        fake.clear_log();
        live.apply(&other).map(drop).unwrap();
        assert_eq!(fake.world().engine, ["start fa fa"]);

        fake.clear_log();
        let moved = settings("ctrl+r", Some(("alt+space", "fa")));
        live.apply(&moved).map(drop).unwrap();
        assert_eq!(fake.role("alt+space"), Some(Role::Dictation));
        assert_eq!(fake.role("ctrl+space"), None);
        assert_eq!(fake.world().engine, ["start en-fa fa"]);

        fake.clear_log();
        live.apply(&off).map(drop).unwrap();
        assert_eq!(fake.count(), 1);
        assert_eq!(fake.world().engine, ["stop"]);
    }

    #[test]
    fn an_unrelated_change_touches_nothing() {
        let old = settings("ctrl+r", Some(("ctrl+space", "auto")));
        let (fake, live, _) = running(&old);
        let mut new = old.clone();
        new.proxy_url = Some("http://127.0.0.1:1".into());
        live.apply(&new).map(drop).unwrap();
        assert!(fake.world().ops.is_empty());
        assert!(fake.world().engine.is_empty());
    }

    #[test]
    fn a_taken_hotkey_keeps_the_previous_hotkeys_and_engine() {
        let old = settings("ctrl+r", Some(("ctrl+space", "auto")));
        let (fake, live, _) = running(&old);
        fake.take("alt+g");
        let failures = live
            .apply(&settings("alt+g", Some(("ctrl+space", "fa"))))
            .map(drop)
            .unwrap_err();
        assert_eq!(
            failures,
            [Failure {
                role: Role::Rewrite,
                hotkey: "alt+g".into(),
                reason: "another app already uses it".into()
            }]
        );
        assert_eq!(fake.role("ctrl+r"), Some(Role::Rewrite));
        assert!(fake.world().engine.is_empty());
        assert_eq!(fake.world().tooltip.as_deref(), Some("ctrl+r"));
        if DICTATION {
            assert_eq!(fake.role("ctrl+space"), Some(Role::Dictation));
        }
    }

    #[cfg(feature = "dictation")]
    #[test]
    fn one_failure_also_undoes_the_hotkey_that_did_register() {
        let old = settings("ctrl+r", Some(("ctrl+space", "auto")));
        let (fake, live, _) = running(&old);
        fake.take("alt+space");
        let failures = live
            .apply(&settings("alt+g", Some(("alt+space", "auto"))))
            .map(drop)
            .unwrap_err();
        assert_eq!(failures[0].role, Role::Dictation);
        assert_eq!(fake.role("ctrl+r"), Some(Role::Rewrite));
        assert_eq!(fake.role("ctrl+space"), Some(Role::Dictation));
        assert_eq!(fake.count(), 2);
    }

    #[cfg(feature = "dictation")]
    #[test]
    fn the_two_hotkeys_can_be_swapped() {
        let old = settings("ctrl+r", Some(("ctrl+space", "auto")));
        let (fake, live, _) = running(&old);
        live.apply(&settings("ctrl+space", Some(("ctrl+r", "auto"))))
            .map(drop)
            .unwrap();
        assert_eq!(fake.role("ctrl+space"), Some(Role::Rewrite));
        assert_eq!(fake.role("ctrl+r"), Some(Role::Dictation));
        assert!(fake.world().engine.is_empty());
    }

    #[test]
    fn a_hotkey_that_was_already_broken_does_not_block_other_changes() {
        let fake = Fake::default();
        fake.take("ctrl+r");
        let busy: &'static AtomicBool = Box::leak(Box::default());
        let live = Live::new(Box::new(fake.clone()), Box::new(fake.clone()), busy);
        let old = settings("ctrl+r", None);
        assert_eq!(live.start(&old).len(), 1);
        live.apply(&old).map(drop).unwrap();
        // Once it is free, the next save registers it.
        fake.release("ctrl+r");
        live.apply(&old).map(drop).unwrap();
        assert_eq!(fake.role("ctrl+r"), Some(Role::Rewrite));
    }

    #[test]
    fn restore_brings_back_what_ran_before() {
        let old = settings("ctrl+r", None);
        let (fake, live, _) = running(&old);
        let new = settings("alt+g", Some(("ctrl+space", "auto")));
        let snapshot = live.apply(&new).ok().unwrap();
        live.restore(snapshot);
        assert_eq!(fake.role("ctrl+r"), Some(Role::Rewrite));
        assert_eq!(fake.count(), 1);
        if DICTATION {
            assert_eq!(fake.world().engine.last().unwrap(), "stop");
        }
    }

    #[test]
    fn a_change_waits_for_the_work_in_progress() {
        let old = settings("ctrl+r", None);
        let (_, live, busy) = running(&old);
        let new = settings("alt+g", None);
        let work = Busy::acquire(busy).unwrap();
        let (done, waited) = std::sync::mpsc::channel();
        let waiting = {
            let (live, new) = (live.clone(), new.clone());
            thread::spawn(move || {
                let idle = live.wait_until_idle(&new);
                done.send(()).unwrap();
                idle.map(|held| held.is_some())
            })
        };
        assert!(waited.recv_timeout(Duration::from_millis(60)).is_err());
        drop(work);
        assert_eq!(waiting.join().unwrap(), Ok(true));
        assert!(!busy.load(Ordering::SeqCst), "the flag is stuck");
    }

    #[test]
    fn an_unrelated_change_does_not_wait() {
        let old = settings("ctrl+r", None);
        let (_, live, busy) = running(&old);
        let _work = Busy::acquire(busy).unwrap();
        assert_eq!(live.wait_until_idle(&old).map(|b| b.is_some()), Ok(false));
    }

    #[test]
    fn waiting_gives_up_rather_than_hang() {
        let (_, live, busy) = running(&settings("ctrl+r", None));
        let _work = Busy::acquire(busy).unwrap();
        assert!(live.wait_until_idle(&settings("alt+g", None)).is_err());
    }

    #[test]
    fn suspend_frees_the_hotkeys_and_resume_brings_them_back() {
        let old = settings("ctrl+r", Some(("ctrl+space", "auto")));
        let (fake, live, busy) = running(&old);
        let before = fake.count();
        assert_eq!(live.suspend(), Ok(Duration::from_millis(150)));
        assert_eq!(fake.count(), 0);
        assert!(!busy.load(Ordering::SeqCst));
        live.resume().unwrap();
        assert_eq!(fake.count(), before);
        assert!(fake.world().engine.is_empty(), "the engine was reloaded");
        // Resuming twice, or without a suspend, does nothing.
        fake.clear_log();
        live.resume().unwrap();
        assert!(fake.world().ops.is_empty());
    }

    #[test]
    fn suspend_is_refused_while_a_hotkey_is_in_use() {
        let (fake, live, busy) = running(&settings("ctrl+r", None));
        let _work = Busy::acquire(busy).unwrap();
        assert!(live.suspend().is_err());
        assert_eq!(fake.count(), 1);
    }

    #[test]
    fn a_silent_page_gets_its_hotkeys_back() {
        let (fake, live, _) = running(&settings("ctrl+r", None));
        live.suspend().unwrap();
        assert!(eventually(|| fake.count() == 1));
    }

    #[test]
    fn repeating_suspend_extends_the_lease() {
        let (fake, live, _) = running(&settings("ctrl+r", None));
        for _ in 0..6 {
            live.suspend().unwrap();
            thread::sleep(Duration::from_millis(50));
            assert_eq!(fake.count(), 0);
        }
        assert!(eventually(|| fake.count() == 1));
    }

    #[test]
    fn a_save_while_suspended_resumes_with_the_new_hotkey() {
        let old = settings("ctrl+r", None);
        let (fake, live, _) = running(&old);
        live.suspend().unwrap();
        live.apply(&settings("alt+g", None)).map(drop).unwrap();
        assert_eq!(fake.role("alt+g"), Some(Role::Rewrite));
        assert_eq!(fake.count(), 1);
    }

    #[test]
    fn a_hotkey_taken_while_suspended_is_reported() {
        let (fake, live, _) = running(&settings("ctrl+r", None));
        live.suspend().unwrap();
        fake.take("ctrl+r");
        let failures = live.resume().unwrap_err();
        assert_eq!(failures[0].hotkey, "ctrl+r");
        assert_eq!(fake.world().reports, failures);
        assert_eq!(fake.world().tooltip, None);
    }

    #[test]
    fn losing_the_old_hotkey_during_a_rollback_is_reported() {
        let old = settings("ctrl+r", None);
        let (fake, live, _) = running(&old);
        fake.take("alt+g");
        // Another app grabs the old hotkey as soon as it is released.
        fake.world().grabbed_on_release = Some("ctrl+r".parse().unwrap());
        live.apply(&settings("alt+g", None)).map(drop).unwrap_err();
        let reports = fake.world().reports.clone();
        assert_eq!(reports.len(), 1, "{reports:?}");
        assert_eq!(reports[0].hotkey, "ctrl+r");
        assert_eq!(fake.world().tooltip, None);
    }

    #[cfg(feature = "dictation")]
    #[test]
    fn no_engine_is_loaded_for_a_hotkey_that_does_not_work() {
        let fake = Fake::default();
        fake.take("ctrl+space");
        let busy: &'static AtomicBool = Box::leak(Box::default());
        let live = Live::new(Box::new(fake.clone()), Box::new(fake.clone()), busy);
        let old = settings("ctrl+r", Some(("ctrl+space", "auto")));
        assert_eq!(live.start(&old).len(), 1);
        assert!(fake.world().engine.is_empty());
        // Once it is free, a save brings up both.
        fake.release("ctrl+space");
        live.apply(&old).map(drop).unwrap();
        assert_eq!(fake.role("ctrl+space"), Some(Role::Dictation));
        assert_eq!(fake.world().engine, ["start en-fa auto"]);
    }

    #[test]
    fn a_notification_says_what_is_off_and_what_to_do() {
        let failure = |role| Failure {
            role,
            hotkey: "ctrl+space".into(),
            reason: "another app already uses it".into(),
        };
        let (title, body) = notification(&failure(Role::Dictation));
        assert_eq!(title, "Dictation error");
        assert!(body.starts_with(
            "Dictation is off: could not register ctrl+space (another app already uses it)."
        ));
        let (title, body) = notification(&failure(Role::Rewrite));
        assert_eq!(title, "GhostWriter hotkey error");
        assert!(body.starts_with("Rewriting has no hotkey: could not register ctrl+space"));
    }

    #[test]
    fn an_unusable_rewrite_hotkey_is_reported_at_startup() {
        let fake = Fake::default();
        let busy: &'static AtomicBool = Box::leak(Box::default());
        let live = Live::new(Box::new(fake.clone()), Box::new(fake.clone()), busy);
        let failures = live.start(&settings("ctrl+nonsense", None));
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].role, Role::Rewrite);
        assert_eq!(failures[0].hotkey, "ctrl+nonsense");
        assert_eq!(fake.world().reports, failures);
    }

    #[test]
    fn the_command_key_is_called_what_the_system_calls_it() {
        let name = if cfg!(target_os = "macos") {
            "cmd+r"
        } else {
            "super+r"
        };
        assert_eq!(label("super+r".parse().unwrap()), name);
    }

    #[test]
    fn a_failure_names_the_hotkey_and_the_reason() {
        let failure = Failure {
            role: Role::Dictation,
            hotkey: "ctrl+space".into(),
            reason: reason("Failed: HotKey already registered: HotKey { .. }"),
        };
        assert_eq!(
            failure.to_string(),
            "Could not register ctrl+space for dictation: another app already uses it"
        );
        assert_eq!(reason("Unknown scancode"), "Unknown scancode");
    }

    #[test]
    fn leaving_the_settings_window_ends_recording() {
        assert!(ends_recording(&WindowEvent::Focused(false)));
        assert!(ends_recording(&WindowEvent::Destroyed));
        assert!(!ends_recording(&WindowEvent::Focused(true)));
    }

    #[test]
    fn a_replaced_or_stopped_engine_is_freed() {
        let current: Arc<Mutex<Option<Arc<String>>>> = Arc::default();
        let mut slot = EngineSlot::new(current.clone(), |m, l| format!("{m} {l}"));
        let engine = || -> Weak<String> {
            Arc::downgrade(current.lock().unwrap().as_ref().expect("no engine"))
        };
        slot.start("en-fa", "en");
        let first = engine();
        slot.start("en-fa", "fa");
        assert!(first.upgrade().is_none());
        let second = engine();
        slot.stop();
        assert!(second.upgrade().is_none());
    }
}
