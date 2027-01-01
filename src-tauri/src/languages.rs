//! The languages of the dictation panel: what the shipped catalogue offers,
//! which packs are installed, and choosing, downloading and removing them.
//!
//! The page names a language code or an installed pack, never a URL or a path.

use crate::config::DictationConfig;
use crate::settings::{ApiError, Ctx};
use download::{check_destination, remove_leftovers, Cancel, Job, Progress, Stop};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

mod download;

/// How long quitting waits for a download to remove its files.
const QUIT_WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Deserialize)]
pub struct Catalogue {
    pub packs: Vec<CataloguePack>,
    pub languages: Vec<CatalogueLanguage>,
}

impl Catalogue {
    /// The one in src-tauri/catalogue.json.
    pub fn shipped() -> Self {
        serde_json::from_str(include_str!("../catalogue.json"))
            .expect("catalogue.json is checked by tests")
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CataloguePack {
    pub name: String,
    pub url: String,
    pub gz_size: u64,
    pub gz_sha256: String,
    pub size: u64,
    pub sha256: String,
    pub languages: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CatalogueLanguage {
    pub code: String,
    pub name: String,
    /// The preferred pack.
    pub pack: String,
}

/// The language codes of a pack file, found by loading it. The folders hold
/// the other model files.
pub type Probe = Arc<dyn Fn(&Path, &[PathBuf]) -> Result<Vec<String>, String> + Send + Sync>;

/// Creates the file at a path.
pub type Create = Arc<dyn Fn(&Path) -> std::io::Result<fs::File> + Send + Sync>;
/// Told the name of a stage.
pub type OnStage = Arc<dyn Fn(&str) + Send + Sync>;

/// The app uses `default`; tests replace the catalogue, loader and limits.
#[derive(Clone)]
pub struct Options {
    pub catalogue: Catalogue,
    pub probe: Probe,
    /// The one origin that may be used without HTTPS: a test's mock server.
    pub insecure_origin: Option<String>,
    /// Whether to use the system's proxy when none is saved.
    pub system_proxy: bool,
    /// How long the server may send nothing.
    pub stall: Duration,
    /// Creates a temporary file; tests make a full disk with it.
    pub create: Option<Create>,
    /// Told each stage of a download as it starts.
    pub on_stage: Option<OnStage>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            catalogue: Catalogue::shipped(),
            #[cfg(feature = "dictation")]
            probe: Arc::new(|path, dirs| {
                crate::dictation::file_languages(path, dirs).map_err(|e| e.to_string())
            }),
            #[cfg(not(feature = "dictation"))]
            probe: Arc::new(|_, _| Err("Dictation is not included in this build".into())),
            insecure_origin: None,
            system_proxy: true,
            stall: Duration::from_secs(30),
            create: None,
            on_stage: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LanguageEntry {
    pub code: String,
    pub name: String,
    /// "in_use", "ready" or "download".
    pub state: &'static str,
    /// The pack that would be used.
    pub pack: String,
    /// Bytes to download, if the state is "download".
    pub download_size: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstalledPack {
    pub name: String,
    /// "bundled", "downloaded" or "added" (put there by hand).
    pub source: &'static str,
    pub languages: Vec<String>,
    pub in_use: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LanguageList {
    pub languages: Vec<LanguageEntry>,
    pub packs: Vec<InstalledPack>,
    pub enabled: bool,
    pub model: String,
    pub language: String,
    /// What "auto" chooses among.
    pub model_languages: Vec<String>,
    /// Whether "auto" can be chosen; it needs the language detector.
    pub auto: bool,
}

/// The progress of a download, or the outcome of a choice.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    /// "idle", "downloading", "unpacking", "checking", "installing", "done",
    /// "failed" or "cancelled".
    pub state: &'static str,
    pub language: Option<String>,
    pub pack: Option<String>,
    pub received: u64,
    pub total: u64,
    /// Whether the language was saved and is in effect.
    pub applied: bool,
    /// Why it failed, or why a finished download was not applied.
    pub message: Option<String>,
}

/// Written beside a downloaded pack. A file that no longer matches it was
/// replaced by hand.
#[derive(Debug, Serialize, Deserialize)]
struct Marker {
    size: u64,
    modified: SystemTime,
    languages: Vec<String>,
}

fn marker_path(pack: &Path) -> PathBuf {
    pack.with_extension("tzf.downloaded.json")
}

/// The languages of `path` if this app downloaded it and it is unchanged.
fn downloaded(path: &Path) -> Option<Vec<String>> {
    let marker: Marker = serde_json::from_slice(&fs::read(marker_path(path)).ok()?).ok()?;
    let meta = fs::symlink_metadata(path).ok()?;
    (meta.is_file() && meta.len() == marker.size && meta.modified().ok()? == marker.modified)
        .then_some(marker.languages)
}

type FileId = (PathBuf, u64, Option<SystemTime>);

/// What `Ctx` keeps between commands.
pub struct Downloads {
    options: Options,
    /// Languages of packs added by hand, so that each file is loaded once.
    probed: Mutex<HashMap<FileId, Vec<String>>>,
    /// The running download, or how the last one ended.
    current: Mutex<Option<Current>>,
}

struct Current {
    status: Status,
    cancel: Arc<Cancel>,
    /// The model and language in the settings when it started.
    before: (String, String),
    /// Another language was chosen meanwhile.
    superseded: bool,
    /// The pack is being installed; cancelling is too late.
    committed: bool,
}

impl Current {
    fn active(&self) -> bool {
        !matches!(self.status.state, "done" | "failed" | "cancelled")
    }
}

impl std::fmt::Debug for Downloads {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Downloads")
    }
}

impl Downloads {
    pub fn new(options: Options) -> Self {
        Self {
            options,
            probed: Mutex::default(),
            current: Mutex::default(),
        }
    }

    fn status(&self) -> Status {
        lock(&self.current).as_ref().map_or_else(
            || Status {
                state: "idle",
                ..Status::default()
            },
            |c| c.status.clone(),
        )
    }

    fn update(&self, change: impl FnOnce(&mut Current)) {
        if let Some(current) = lock(&self.current).as_mut() {
            change(current);
        }
    }
}

impl Progress for Downloads {
    fn stage(&self, stage: &'static str) {
        self.update(|c| c.status.state = stage);
        if let Some(hook) = &self.options.on_stage {
            hook(stage);
        }
    }

    fn received(&self, bytes: u64) {
        self.update(|c| c.status.received = bytes);
    }

    fn commit(&self, install: &mut dyn FnMut() -> Result<(), Stop>) -> Result<(), Stop> {
        // Held, so that a cancel is either in time or refused.
        let mut current = lock(&self.current);
        let current = current.as_mut().ok_or(Stop::Cancelled)?;
        if current.cancel.requested() {
            return Err(Stop::Cancelled);
        }
        install()?;
        current.committed = true;
        Ok(())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn same_code(a: &str, b: &str) -> bool {
    let normal = |code: &str| code.to_lowercase().replace('_', "-");
    normal(a) == normal(b)
}

fn has(languages: &[String], code: &str) -> bool {
    languages.iter().any(|c| same_code(c, code))
}

fn available() -> Result<(), ApiError> {
    if cfg!(feature = "dictation") {
        Ok(())
    } else {
        Err(ApiError::new(
            "unavailable",
            "Dictation is not included in this build",
        ))
    }
}

/// Which installed pack to use for `code`: the selected one, then the
/// catalogue's preferred one, then any.
fn installed_pack<'a>(
    packs: &'a [InstalledPack],
    code: &str,
    preferred: &str,
) -> Option<&'a InstalledPack> {
    packs
        .iter()
        .filter(|p| has(&p.languages, code))
        .min_by_key(|p| (!p.in_use, p.name != preferred))
}

impl Ctx {
    fn installed(&self, selected: &str) -> Result<Vec<InstalledPack>, ApiError> {
        let downloads = &self.downloads;
        let mut installed = Vec::new();
        for pack in self.packs()? {
            let Some(path) = self
                .model_dirs
                .iter()
                .map(|d| d.join(format!("{}.tzf", pack.name)))
                .find(|p| p.is_file())
            else {
                continue;
            };
            let known = downloads
                .options
                .catalogue
                .packs
                .iter()
                .find(|p| p.name == pack.name)
                .map(|p| p.languages.clone());
            let (source, languages) = if !pack.user {
                ("bundled", known.unwrap_or_else(|| self.probe_once(&path)))
            } else if let Some(languages) = downloaded(&path) {
                ("downloaded", languages)
            } else {
                ("added", self.probe_once(&path))
            };
            installed.push(InstalledPack {
                in_use: pack.name == selected,
                name: pack.name,
                source,
                languages,
            });
        }
        Ok(installed)
    }

    /// No languages for a pack that does not load.
    fn probe_once(&self, path: &Path) -> Vec<String> {
        let meta = fs::metadata(path).ok();
        let id = (
            path.to_path_buf(),
            meta.as_ref().map_or(0, |m| m.len()),
            meta.and_then(|m| m.modified().ok()),
        );
        lock(&self.downloads.probed)
            .entry(id)
            .or_insert_with(|| {
                (self.downloads.options.probe)(path, &self.model_dirs).unwrap_or_else(|e| {
                    log::warn!("Could not load {}: {e}", path.display());
                    Vec::new()
                })
            })
            .clone()
    }

    pub fn list_languages(&self) -> Result<LanguageList, ApiError> {
        available()?;
        self.remove_leftover_downloads();
        let DictationConfig {
            enabled,
            model,
            language,
            ..
        } = self.load()?.dictation;
        let packs = self.installed(&model)?;
        let catalogue = &self.downloads.options.catalogue;
        let languages = catalogue
            .languages
            .iter()
            .map(|entry| {
                let ready = installed_pack(&packs, &entry.code, &entry.pack);
                let state = match ready {
                    Some(p) if p.in_use && same_code(&language, &entry.code) => "in_use",
                    Some(_) => "ready",
                    None => "download",
                };
                LanguageEntry {
                    code: entry.code.clone(),
                    name: entry.name.clone(),
                    state,
                    pack: ready.map_or(&entry.pack, |p| &p.name).clone(),
                    download_size: catalogue
                        .packs
                        .iter()
                        .find(|p| ready.is_none() && p.name == entry.pack)
                        .map(|p| p.gz_size),
                }
            })
            .collect();
        let model_languages = packs
            .iter()
            .find(|p| p.in_use)
            .map(|p| p.languages.clone())
            .unwrap_or_default();
        Ok(LanguageList {
            languages,
            packs,
            enabled,
            model,
            language,
            model_languages,
            auto: self.has_detector(),
        })
    }

    fn has_detector(&self) -> bool {
        self.model_dirs
            .iter()
            .any(|d| d.join("tinylid.bin").is_file())
    }

    /// The caller holds `saving`.
    fn choose_installed(
        &self,
        selected: &str,
        pack: &str,
        language: &str,
    ) -> Result<Status, ApiError> {
        // Only a name from the list reaches the settings.
        let installed = self.installed(selected)?;
        let found = installed
            .iter()
            .find(|p| p.name == pack)
            .ok_or_else(|| ApiError::field("pack", "This pack is not installed"))?;
        if language == "auto" {
            if !self.has_detector() {
                return Err(ApiError::field(
                    "language",
                    "Automatic needs tinylid.bin, which is missing",
                ));
            }
            if found.languages.is_empty() {
                return Err(ApiError::field("pack", "This pack does not load"));
            }
        } else if !found.languages.iter().any(|c| c == language) {
            return Err(ApiError::field(
                "language",
                "This pack does not have that language",
            ));
        }
        self.apply_choice(pack, language)
    }

    /// Saves and loads an installed choice. The caller holds `saving`.
    fn apply_choice(&self, pack: &str, language: &str) -> Result<Status, ApiError> {
        self.use_pack(pack, language)?;
        // Chosen now, whatever is still downloading.
        let mut current = lock(&self.downloads.current);
        match current.as_mut() {
            Some(c) if c.active() => c.superseded = true,
            _ => *current = None,
        }
        Ok(Status {
            state: "done",
            language: Some(language.to_string()),
            pack: Some(pack.to_string()),
            applied: true,
            ..Status::default()
        })
    }

    /// Uses an installed pack at once, or starts downloading one. Returns the
    /// status of this choice, or of the download that goes on.
    pub fn choose_language(&self, language: &str) -> Result<Status, ApiError> {
        self.choose(language, None)
    }

    /// As `choose_language`; with `pack`, only that installed pack is used.
    pub fn choose(&self, language: &str, pack: Option<&str>) -> Result<Status, ApiError> {
        available()?;
        let downloads = &self.downloads;
        let catalogue = &downloads.options.catalogue;
        if pack.is_some() || language == "auto" {
            let _saving = lock(&self.saving);
            let selected = self.load()?.dictation.model;
            return self.choose_installed(&selected, pack.unwrap_or(&selected), language);
        }
        let entry = catalogue
            .languages
            .iter()
            .find(|l| l.code == language)
            .ok_or_else(|| ApiError::field("language", "Choose a language from the list"))?;
        let _saving = lock(&self.saving);
        let dictation = self.load()?.dictation;
        self.remove_leftover_downloads();
        let packs = self.installed(&dictation.model)?;

        if let Some(pack) = installed_pack(&packs, &entry.code, &entry.pack) {
            return self.apply_choice(&pack.name, &entry.code);
        }

        let mut current = lock(&downloads.current);
        if let Some(running) = current.as_mut().filter(|c| c.active()) {
            let coming = catalogue.packs.iter().any(|p| {
                running.status.pack.as_ref() == Some(&p.name) && has(&p.languages, &entry.code)
            });
            if !coming {
                return Err(ApiError::new(
                    "busy",
                    "Another language is downloading; wait for it or cancel it",
                ));
            }
            if running.cancel.requested() {
                return Err(ApiError::new(
                    "busy",
                    "The download is still being cancelled; try again in a moment",
                ));
            }
            running.status.language = Some(entry.code.clone());
            // This is the latest choice, over any made since it started.
            running.before = (dictation.model, dictation.language);
            running.superseded = false;
            return Ok(running.status.clone());
        }

        let pack = catalogue
            .packs
            .iter()
            .find(|p| p.name == entry.pack)
            .ok_or_else(|| ApiError::new("internal", "The catalogue has no such pack"))?
            .clone();
        let dir = self.user_models()?;
        check_destination(&dir.join(format!("{}.tzf", pack.name)))
            .map_err(|e| ApiError::new("io", e))?;
        let proxy = self.saved_proxy()?;
        let cancel = Arc::new(Cancel::default());
        let status = Status {
            state: "downloading",
            language: Some(entry.code.clone()),
            pack: Some(pack.name.clone()),
            total: pack.gz_size,
            ..Status::default()
        };
        *current = Some(Current {
            status: status.clone(),
            cancel: cancel.clone(),
            before: (dictation.model, dictation.language),
            superseded: false,
            committed: false,
        });
        drop(current);

        let ctx = self.clone();
        thread::spawn(move || ctx.run_download(&pack, &dir, proxy.as_deref(), &cancel));
        Ok(status)
    }

    /// Saves the pack and language and loads them. The caller holds `saving`.
    fn use_pack(&self, model: &str, language: &str) -> Result<(), ApiError> {
        let mut next = self.load()?;
        next.dictation.model = model.to_string();
        next.dictation.language = language.to_string();
        // A recording keeps its engine, so nothing changes during one.
        let _idle = match &self.live {
            Some(live) => live
                .idle_for_engine(&next)
                .map_err(|e| ApiError::new("busy", e))?,
            None => None,
        };
        let saved = self.save_dictation(model, language)?;
        if let Some(live) = &self.live {
            live.load_engine(&saved);
        }
        Ok(())
    }

    fn run_download(&self, pack: &CataloguePack, dir: &Path, proxy: Option<&str>, cancel: &Cancel) {
        let downloads = &*self.downloads;
        let job = Job {
            options: &downloads.options,
            pack,
            dir,
            model_dirs: &self.model_dirs,
            proxy,
            cancel,
        };
        log::info!("Downloading the dictation pack {}", pack.name);
        // A panic must not leave a download that never ends.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job.run(downloads)))
            .unwrap_or_else(|_| Err(Stop::Failed("The download failed".into())));
        match result {
            Ok(()) => self.apply_download(),
            Err(Stop::Cancelled) => {
                log::info!("Download of {} cancelled", pack.name);
                downloads.update(|c| c.status.state = "cancelled");
            }
            Err(Stop::Failed(message)) => {
                log::warn!("Download of {} failed: {message}", pack.name);
                downloads.update(|c| {
                    c.status.state = "failed";
                    c.status.message = Some(message);
                });
            }
        }
    }

    /// Selects the language of a pack just installed, unless that would
    /// override a later choice.
    fn apply_download(&self) {
        let downloads = &*self.downloads;
        // In turn with Save and with other choices.
        let _saving = lock(&self.saving);
        let Some((pack, language, before, superseded)) =
            lock(&downloads.current).as_ref().and_then(|c| {
                Some((
                    c.status.pack.clone()?,
                    c.status.language.clone()?,
                    c.before.clone(),
                    c.superseded,
                ))
            })
        else {
            return;
        };
        let now = self
            .load()
            .map(|s| (s.dictation.model, s.dictation.language));
        let outcome = match now {
            Err(_) => Err("config.json cannot be read and was left unchanged".to_string()),
            Ok(now) if now != (pack.clone(), language.clone()) && (superseded || now != before) => {
                Err("you chose another language meanwhile, which was kept".to_string())
            }
            Ok(_) => self.use_pack(&pack, &language).map_err(|e| e.message),
        };
        log::info!("The dictation pack {pack} is installed");
        downloads.update(|c| {
            c.status.state = "done";
            c.status.applied = outcome.is_ok();
            c.status.message = outcome
                .err()
                .map(|why| format!("The language is installed and ready, but not selected: {why}"));
        });
    }

    pub fn download_status(&self) -> Result<Status, ApiError> {
        available()?;
        Ok(self.downloads.status())
    }

    /// Asks the download to stop; the status says when it has. Nothing happens
    /// if there is none, or its pack is already being installed.
    pub fn cancel_download(&self) -> Result<Status, ApiError> {
        available()?;
        if let Some(current) = lock(&self.downloads.current).as_ref() {
            if current.active() && !current.committed {
                current.cancel.request();
            }
        }
        Ok(self.downloads.status())
    }

    /// For quitting: cancels and waits until the temporary files are gone.
    pub fn stop_download(&self) {
        let _ = self.cancel_download();
        let started = Instant::now();
        while lock(&self.downloads.current)
            .as_ref()
            .is_some_and(|c| c.active() && !c.committed)
            && started.elapsed() < QUIT_WAIT
        {
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn user_models(&self) -> Result<PathBuf, ApiError> {
        self.model_dirs
            .first()
            .cloned()
            .ok_or_else(|| ApiError::new("io", "There is no models folder"))
    }

    /// Removes what a crash left, unless a download is using those names.
    pub fn remove_leftover_downloads(&self) {
        let current = lock(&self.downloads.current);
        if !current.as_ref().is_some_and(Current::active) {
            if let Ok(dir) = self.user_models() {
                remove_leftovers(&dir);
            }
        }
    }

    /// Removes a downloaded pack that is not selected.
    pub fn remove_language_pack(&self, pack: &str) -> Result<LanguageList, ApiError> {
        available()?;
        let refuse = |message: &str| ApiError::field("pack", message);
        {
            let _saving = lock(&self.saving);
            let selected = self.load()?.dictation.model;
            // Only a name from the list reaches a path.
            let installed = self.installed(&selected)?;
            let found = installed
                .iter()
                .find(|p| p.name == pack && p.source == "downloaded")
                .ok_or_else(|| refuse("Only a downloaded pack can be removed"))?;
            if found.in_use {
                return Err(refuse("This pack is in use; choose another language first"));
            }
            let path = self.user_models()?.join(format!("{}.tzf", found.name));
            fs::remove_file(&path)
                .map_err(|e| ApiError::new("io", format!("Could not remove the pack: {e}")))?;
            let _ = fs::remove_file(marker_path(&path));
        }
        self.list_languages()
    }
}
