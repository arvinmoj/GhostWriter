//! What the settings panel can do, without any window: every command in
//! `commands` is a thin wrapper around a method of `Ctx`.
//!
//! Nothing returned from here holds a key. See docs/settings-ui-api.md.

use crate::api::{ApiClient, GeminiClient, OpenRouterClient, GEMINI_BASE_URL};
use crate::config::{self, DictationConfig, HotkeyConfig, Provider, ProviderProfile, Settings};
use crate::instructions::{self, InstructionError, InstructionInfo, DEFAULT_FILE};
use crate::live::{Failure, Live, Role};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use url::Url;

/// Instruction files are prompts; anything far larger is a mistake.
const MAX_INSTRUCTION_BYTES: usize = 1024 * 1024;
const MAX_ERROR_CHARS: usize = 400;
const TEST_TIMEOUT: Duration = Duration::from_secs(30);
const TEST_INSTRUCTION: &str = "Reply with the single word OK.";
const TEST_TEXT: &str = "Connection test.";

/// Makes each read-change-write of config.json one step.
static CONFIG_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

impl FieldError {
    fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

/// The error shape of every command.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ApiError {
    pub code: &'static str,
    pub message: String,
    pub fields: Vec<FieldError>,
}

impl ApiError {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            fields: Vec::new(),
        }
    }

    fn invalid(fields: Vec<FieldError>) -> Self {
        Self {
            code: "validation",
            message: "Some settings are not valid".to_string(),
            fields,
        }
    }

    pub(crate) fn field(field: &str, message: impl Into<String>) -> Self {
        Self::invalid(vec![FieldError::new(field, message)])
    }
}

impl From<InstructionError> for ApiError {
    fn from(e: InstructionError) -> Self {
        match e {
            InstructionError::InvalidName
            | InstructionError::AlreadyExists
            | InstructionError::Protected
            | InstructionError::NotPlainFile => Self::field("name", e.to_string()),
            _ => Self::new("instruction", e.to_string()),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfileView {
    pub id: String,
    pub name: String,
    pub provider: Provider,
    pub model: String,
    pub api_base_url: Option<String>,
    pub has_key: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SettingsView {
    pub profiles: Vec<ProfileView>,
    pub active_profile: String,
    pub instruction_file: PathBuf,
    pub hotkey: HotkeyConfig,
    pub proxy_url: Option<String>,
    pub dictation: DictationConfig,
    pub dictation_available: bool,
    pub config_dir: PathBuf,
    pub version: &'static str,
    /// Set when config.json cannot be read; the rest then shows defaults and
    /// every change is refused.
    pub config_error: Option<String>,
}

/// A profile as the page sends it. It has no key: see `Ctx::set_key`.
#[derive(Debug, Clone, Deserialize)]
pub struct ProfileInput {
    /// An id from the view, or any new `new-…` id for a profile to add.
    pub id: String,
    pub name: String,
    pub provider: Provider,
    pub model: String,
    #[serde(default)]
    pub api_base_url: Option<String>,
}

/// Everything the Save button sends. Other fields of the view are ignored.
#[derive(Debug, Clone, Deserialize)]
pub struct SettingsUpdate {
    pub profiles: Vec<ProfileInput>,
    pub active_profile: String,
    pub instruction_file: PathBuf,
    pub hotkey: HotkeyConfig,
    #[serde(default)]
    pub proxy_url: Option<String>,
    pub dictation: DictationConfig,
    /// The page did not edit the pack or language: keep the file's, which a
    /// download may have changed meanwhile.
    #[serde(default)]
    pub keep_language: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Pack {
    pub name: String,
    /// In the user's models folder, not the one bundled with the app.
    pub user: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PackLanguages {
    /// Whether "auto" can be offered; it needs the language detector.
    pub auto: bool,
    pub languages: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstructionList {
    pub files: Vec<InstructionInfo>,
    pub selected: PathBuf,
    /// The selected file's name if it is in the instructions folder.
    pub selected_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstructionText {
    pub path: PathBuf,
    pub content: String,
}

/// Where the commands read and write. Tests point it at temporary folders.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub config_dir: PathBuf,
    /// Searched in order; the first is the user's.
    pub model_dirs: Vec<PathBuf>,
    /// Google ignores `api_base_url`; tests replace this with a mock.
    pub gemini_url: String,
    /// The running hotkeys and engine; `None` if there are none to update.
    pub live: Option<Arc<Live>>,
    /// Language packs being downloaded; shared by every clone.
    pub downloads: Arc<crate::languages::Downloads>,
    /// Makes saves apply in turn, also while one waits for work to finish.
    pub(crate) saving: Arc<Mutex<()>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Suspension {
    /// The hotkeys come back after this long unless suspended again.
    pub lease_ms: u64,
}

impl Ctx {
    pub fn new(config_dir: PathBuf, model_dirs: Vec<PathBuf>) -> Self {
        Self {
            config_dir,
            model_dirs,
            gemini_url: GEMINI_BASE_URL.to_string(),
            live: None,
            downloads: Arc::new(crate::languages::Downloads::new(Default::default())),
            saving: Arc::default(),
        }
    }

    // ---- reading ----

    fn config_path(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }

    fn instructions_dir(&self) -> PathBuf {
        self.config_dir.join("instructions")
    }

    /// The settings on disk; defaults if there is no file yet. Never writes.
    pub(crate) fn load(&self) -> Result<Settings, ApiError> {
        let path = self.config_path();
        if !path.exists() {
            let mut settings = Settings {
                instruction_file: self.instructions_dir().join(DEFAULT_FILE),
                ..Settings::default()
            };
            settings.sync_profiles();
            return Ok(settings);
        }
        config::load_settings_at(&path)
            .map_err(|e| ApiError::new("config_unreadable", e.to_string()))
    }

    fn lock() -> MutexGuard<'static, ()> {
        CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Loads, changes and saves. Nothing is written if `change` fails.
    fn change(
        &self,
        change: impl FnOnce(&mut Settings) -> Result<(), ApiError>,
    ) -> Result<Settings, ApiError> {
        let _lock = Self::lock();
        let mut settings = self.load()?;
        convert_raw_key(&mut settings)?;
        change(&mut settings)?;
        self.write(&settings)?;
        Ok(settings)
    }

    /// Changes `dictation.model` and `dictation.language` in the file and
    /// nothing else: not even what a load would tidy up.
    pub(crate) fn save_dictation(&self, model: &str, language: &str) -> Result<Settings, ApiError> {
        let _lock = Self::lock();
        // Refuses a file that does not parse.
        let mut settings = self.load()?;
        settings.dictation.model = model.to_string();
        settings.dictation.language = language.to_string();
        let path = self.config_path();
        if !path.exists() {
            self.write(&settings)?;
            return Ok(settings);
        }
        let io = |e: String| ApiError::new("io", e);
        let text = fs::read_to_string(&path).map_err(|e| io(e.to_string()))?;
        let unreadable = |e: String| ApiError::new("config_unreadable", e);
        let mut file: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| unreadable(e.to_string()))?;
        let object = file
            .as_object_mut()
            .ok_or_else(|| unreadable("config.json is not an object".into()))?;
        let dictation = object
            .entry("dictation")
            .or_insert_with(|| serde_json::json!({}));
        if !dictation.is_object() {
            *dictation = serde_json::json!({});
        }
        dictation["model"] = model.into();
        dictation["language"] = language.into();
        let content = serde_json::to_string_pretty(&file).map_err(|e| io(e.to_string()))?;
        config::write_atomic(&path, content.as_bytes()).map_err(|e| io(e.to_string()))?;
        Ok(settings)
    }

    /// The proxy as it is written in the file. `load` drops one it cannot
    /// use, which must not turn a download into a direct connection.
    pub(crate) fn saved_proxy(&self) -> Result<Option<String>, ApiError> {
        let unreadable = |e: String| ApiError::new("config_unreadable", e);
        let text = match fs::read_to_string(self.config_path()) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(unreadable(e.to_string())),
        };
        let file: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| unreadable(e.to_string()))?;
        Ok(non_blank(file["proxy_url"].as_str()))
    }

    fn write(&self, settings: &Settings) -> Result<(), ApiError> {
        let io = |e: String| ApiError::new("io", e);
        fs::create_dir_all(&self.config_dir).map_err(|e| io(e.to_string()))?;
        config::save_settings_at(&self.config_path(), settings).map_err(|e| io(e.to_string()))
    }

    pub fn view(&self) -> SettingsView {
        let (settings, error) = match self.load() {
            Ok(settings) => (settings, None),
            Err(e) => (Settings::default(), Some(e.message)),
        };
        self.view_of(&settings, error)
    }

    fn view_of(&self, s: &Settings, config_error: Option<String>) -> SettingsView {
        let raw_key = s.api_key.as_deref().is_some_and(|k| !k.is_empty());
        let profiles = s
            .profiles
            .iter()
            .map(|p| ProfileView {
                id: p.id.clone(),
                name: p.name.clone(),
                provider: p.provider.clone(),
                model: p.model.clone(),
                api_base_url: p.api_base_url.clone(),
                has_key: !p.api_key_encrypted.is_empty() || (raw_key && p.id == s.active_profile),
            })
            .collect();
        SettingsView {
            profiles,
            active_profile: s.active_profile.clone(),
            instruction_file: s.instruction_file.clone(),
            hotkey: s.hotkey.clone(),
            proxy_url: s.proxy_url.clone(),
            dictation: s.dictation.clone(),
            dictation_available: cfg!(feature = "dictation"),
            config_dir: self.config_dir.clone(),
            version: env!("CARGO_PKG_VERSION"),
            config_error,
        }
    }

    // ---- saving ----

    /// Saves and puts the changes into effect. If a new hotkey cannot be
    /// registered, nothing is saved and what ran before keeps running.
    pub fn save(&self, mut update: SettingsUpdate) -> Result<SettingsView, ApiError> {
        let _saving = self.saving.lock().unwrap_or_else(|e| e.into_inner());
        if update.keep_language {
            let saved = self.load()?.dictation;
            update.dictation.model = saved.model;
            update.dictation.language = saved.language;
        }
        // Wait for a rewrite or recording without holding up other commands.
        let _idle = match &self.live {
            Some(live) => {
                let mut next = self.load()?;
                apply(update.clone(), &mut next);
                live.wait_until_idle(&next)
                    .map_err(|e| ApiError::new("busy", e))?
            }
            None => None,
        };

        let _lock = Self::lock();
        let mut settings = self.load()?;
        convert_raw_key(&mut settings)?;
        let errors = self.validate(&update, &settings);
        if !errors.is_empty() {
            return Err(ApiError::invalid(errors));
        }
        apply(update, &mut settings);
        let applied = match &self.live {
            Some(live) => Some((
                live,
                live.apply(&settings)
                    .map_err(|failures| ApiError::invalid(hotkey_errors(&failures)))?,
            )),
            None => None,
        };
        if let Err(e) = self.write(&settings) {
            if let Some((live, previous)) = applied {
                live.restore(previous);
            }
            return Err(e);
        }
        Ok(self.view_of(&settings, None))
    }

    // ---- hotkey recording ----

    pub fn suspend_hotkeys(&self) -> Result<Suspension, ApiError> {
        let lease = match &self.live {
            Some(live) => live.suspend().map_err(|e| ApiError::new("busy", e))?,
            None => Duration::ZERO,
        };
        Ok(Suspension {
            lease_ms: lease.as_millis() as u64,
        })
    }

    pub fn resume_hotkeys(&self) -> Result<(), ApiError> {
        match &self.live {
            Some(live) => live.resume().map_err(|failures| ApiError {
                code: "hotkey",
                message: "A hotkey could not be registered again".to_string(),
                fields: hotkey_errors(&failures),
            }),
            None => Ok(()),
        }
    }

    fn validate(&self, update: &SettingsUpdate, current: &Settings) -> Vec<FieldError> {
        let mut errors = Vec::new();
        let mut add = |field: &str, message: String| errors.push(FieldError::new(field, message));

        if update.profiles.is_empty() {
            add("profiles", "Add at least one provider profile".into());
        }
        let (mut ids, mut names) = (HashSet::new(), HashSet::new());
        for (i, profile) in update.profiles.iter().enumerate() {
            let known = current.profiles.iter().any(|p| p.id == profile.id);
            if !ids.insert(&profile.id) || !(known || profile.id.starts_with("new-")) {
                add(
                    &format!("profiles.{i}.id"),
                    "Unknown or repeated profile; reload the settings".into(),
                );
            }
            for (field, message) in profile_errors(profile) {
                add(&format!("profiles.{i}.{field}"), message);
            }
            let name = profile.name.trim().to_lowercase();
            if !name.is_empty() && !names.insert(name) {
                add(
                    &format!("profiles.{i}.name"),
                    "Another profile has this name".into(),
                );
            }
        }
        if !update
            .profiles
            .iter()
            .any(|p| p.id == update.active_profile)
        {
            add("active_profile", "Choose the profile to use".into());
        }
        if let Some(message) = proxy_error(update.proxy_url.as_deref()) {
            add("proxy_url", message);
        }

        // A file that is already selected may be missing; the app then uses the
        // built-in text. A new one must be in the instructions folder: the page
        // can read and write the selected file, so it must not choose any path.
        let file = &update.instruction_file;
        if *file != current.instruction_file
            && !(self
                .name_in_folder(file)
                .is_some_and(|name| instructions::plain_name(&name).is_ok_and(|n| n == name))
                && file.is_absolute()
                && file.is_file()
                && !self.holds_keys(file))
        {
            add(
                "instruction_file",
                "Choose a file from the instructions folder".into(),
            );
        }

        let rewrite = config::parse_shortcut(&update.hotkey);
        if rewrite.is_err() {
            add("hotkey", "This is not a usable key combination".into());
        }
        let dictation = &update.dictation;
        let talk = config::parse_shortcut(&dictation.hotkey);
        if talk.is_err() {
            add(
                "dictation.hotkey",
                "This is not a usable key combination".into(),
            );
        } else if dictation.enabled && talk.ok() == rewrite.ok() {
            add(
                "dictation.hotkey",
                "Dictation and rewrite need different hotkeys".into(),
            );
        }

        // While dictation is off, a missing pack must not block other settings.
        let previous = &current.dictation;
        if cfg!(feature = "dictation")
            && (dictation.enabled
                || dictation.model != previous.model
                || dictation.language != previous.language)
        {
            if let Some((field, message)) = self.language_error(dictation) {
                add(field, message);
            }
        }
        errors
    }

    #[cfg(feature = "dictation")]
    fn language_error(&self, dictation: &DictationConfig) -> Option<(&'static str, String)> {
        use crate::dictation::{resolve_language, DictationError};
        let pack = match self.languages(&dictation.model) {
            Ok(pack) => pack,
            Err(e) => return Some(("dictation.model", e.message)),
        };
        let languages: Vec<&str> = pack.languages.iter().map(String::as_str).collect();
        match resolve_language(&dictation.language, &languages) {
            Ok(None) if !pack.auto => Some((
                "dictation.language",
                "Automatic needs tinylid.bin, which is missing; choose a language".into(),
            )),
            Ok(_) => None,
            Err(e @ DictationError::UnsupportedLanguage { .. }) => {
                Some(("dictation.language", e.to_string()))
            }
            Err(e) => Some(("dictation.model", e.to_string())),
        }
    }

    #[cfg(not(feature = "dictation"))]
    fn language_error(&self, _dictation: &DictationConfig) -> Option<(&'static str, String)> {
        None
    }

    // ---- keys ----

    /// A blank key keeps the stored one.
    pub fn set_key(&self, id: &str, key: &str) -> Result<SettingsView, ApiError> {
        let key = key.trim();
        if key.is_empty() {
            return Ok(self.view());
        }
        check_key(key)?;
        let encrypted = config::encrypt_api_key(key)
            .map_err(|_| ApiError::new("io", "Could not store the key"))?;
        self.store_key(id, encrypted)
    }

    pub fn remove_key(&self, id: &str) -> Result<SettingsView, ApiError> {
        self.store_key(id, String::new())
    }

    fn store_key(&self, id: &str, encrypted: String) -> Result<SettingsView, ApiError> {
        let settings = self.change(|settings| {
            let profile = settings
                .profiles
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| ApiError::new("not_found", "No such provider profile"))?;
            profile.api_key_encrypted.clone_from(&encrypted);
            if settings.active_profile == id {
                settings.api_key_encrypted = encrypted;
            }
            Ok(())
        })?;
        Ok(self.view_of(&settings, None))
    }

    // ---- connection test ----

    /// One small request with fixed text. `key` is the one typed in the panel;
    /// without it, the stored key of `profile.id` is used.
    pub async fn test_connection(
        &self,
        profile: &ProfileInput,
        key: Option<&str>,
        proxy_url: Option<&str>,
    ) -> Result<(), ApiError> {
        let mut errors: Vec<FieldError> = profile_errors(profile)
            .into_iter()
            .filter(|(field, _)| *field != "name")
            .map(|(field, message)| FieldError::new(field, message))
            .collect();
        if let Some(message) = proxy_error(proxy_url) {
            errors.push(FieldError::new("proxy_url", message));
        }
        if !errors.is_empty() {
            return Err(ApiError::invalid(errors));
        }

        let key = match key.map(str::trim).filter(|k| !k.is_empty()) {
            Some(key) => key.to_string(),
            None => self.stored_key(&profile.id)?,
        };
        check_key(&key)?;

        let model = profile.model.trim().to_string();
        let proxy = non_blank(proxy_url);
        let client = match profile.provider {
            Provider::OpenRouter => match non_blank(profile.api_base_url.as_deref()) {
                Some(url) => OpenRouterClient::new_with_url(key.clone(), model, proxy, url),
                None => OpenRouterClient::new(key.clone(), model, proxy),
            }
            .map(ApiClient::OpenRouter),
            Provider::Google => GeminiClient::new(key.clone(), model, proxy)
                .map(|c| ApiClient::Google(c.with_base_url(self.gemini_url.clone()))),
        };
        let failed = |e: String| {
            // The last line of defence for D7 and D8.
            let message: String = e
                .replace(&key, "[key]")
                .chars()
                .take(MAX_ERROR_CHARS)
                .collect();
            ApiError::new("connection", message)
        };
        let client = client.map_err(failed)?;
        match tokio::time::timeout(
            TEST_TIMEOUT,
            client.refine_text(TEST_INSTRUCTION, TEST_TEXT),
        )
        .await
        {
            Ok(result) => result.map(drop).map_err(failed),
            Err(_) => Err(ApiError::new(
                "connection",
                "The provider did not answer in time",
            )),
        }
    }

    fn stored_key(&self, id: &str) -> Result<String, ApiError> {
        let mut settings = self.load()?;
        convert_raw_key(&mut settings)?;
        let missing = || ApiError::field("api_key", "Enter an API key");
        let stored = settings
            .profiles
            .iter()
            .find(|p| p.id == id && !p.api_key_encrypted.is_empty())
            .ok_or_else(missing)?;
        config::decrypt_api_key(&stored.api_key_encrypted).map_err(|_| {
            ApiError::field("api_key", "The stored key cannot be read; enter it again")
        })
    }

    // ---- dictation packs ----

    /// The `*.tzf` packs, by name. A user pack hides a bundled one.
    pub fn packs(&self) -> Result<Vec<Pack>, ApiError> {
        let mut packs: Vec<Pack> = Vec::new();
        for (i, dir) in self.model_dirs.iter().enumerate() {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_none_or(|e| e != "tzf") || !path.is_file() {
                    continue;
                }
                let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !packs.iter().any(|p| p.name == name) {
                    packs.push(Pack {
                        name: name.to_string(),
                        user: i == 0,
                    });
                }
            }
        }
        packs.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(packs)
    }

    /// Loads the pack to ask it, which takes a moment: not for the UI thread.
    #[cfg(feature = "dictation")]
    pub fn languages(&self, model: &str) -> Result<PackLanguages, ApiError> {
        crate::dictation::pack_languages(model, &self.model_dirs)
            .map(|(languages, auto)| PackLanguages { auto, languages })
            .map_err(|e| ApiError::new("models", e.to_string()))
    }

    #[cfg(not(feature = "dictation"))]
    pub fn languages(&self, _model: &str) -> Result<PackLanguages, ApiError> {
        Err(ApiError::new(
            "unavailable",
            "Dictation is not included in this build",
        ))
    }

    // ---- instructions ----

    pub fn instructions(&self) -> Result<InstructionList, ApiError> {
        let dir = self.instructions_dir();
        let selected = self.load()?.instruction_file;
        let selected_name = self.name_in_folder(&selected);
        Ok(InstructionList {
            files: instructions::list_instructions(&dir)?,
            selected,
            selected_name,
        })
    }

    fn name_in_folder(&self, path: &Path) -> Option<String> {
        let same_folder = path.parent().is_some_and(|parent| {
            let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            real(parent) == real(&self.instructions_dir())
        });
        same_folder
            .then(|| path.file_name()?.to_str().map(str::to_string))
            .flatten()
    }

    /// The path of a listed file, or of the selected one for `None`. The page
    /// never chooses a path.
    fn instruction_path(&self, name: Option<&str>) -> Result<PathBuf, ApiError> {
        let Some(name) = name else {
            return Ok(self.load()?.instruction_file);
        };
        let path = self
            .instructions_dir()
            .join(instructions::plain_name(name)?);
        if !path.is_file() {
            let e = InstructionError::FileNotFound(path.display().to_string());
            return Err(e.into());
        }
        Ok(path)
    }

    /// Whether `path` leads to this app's config, or to any config.json: they
    /// hold keys, and showing one as an instruction would send them to the page.
    fn holds_keys(&self, path: &Path) -> bool {
        let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let path = real(path);
        path == real(&self.config_path())
            || path
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("config.json"))
    }

    /// `instruction_path`, refusing to treat the config as an instruction.
    fn editable_path(&self, name: Option<&str>) -> Result<PathBuf, ApiError> {
        let path = self.instruction_path(name)?;
        if self.holds_keys(&path) {
            return Err(ApiError::new(
                "instruction",
                "A settings file cannot be used as an instruction",
            ));
        }
        Ok(path)
    }

    pub fn read_instruction(&self, name: Option<&str>) -> Result<InstructionText, ApiError> {
        let path = self.editable_path(name)?;
        let io = |e: std::io::Error| ApiError::new("instruction", e.to_string());
        if fs::metadata(&path).map_err(io)?.len() > MAX_INSTRUCTION_BYTES as u64 {
            return Err(ApiError::new(
                "instruction",
                "The file is too large to edit",
            ));
        }
        let content = fs::read_to_string(&path).map_err(io)?;
        Ok(InstructionText { path, content })
    }

    pub fn save_instruction(&self, name: Option<&str>, content: &str) -> Result<(), ApiError> {
        check_content(content)?;
        let path = self.editable_path(name)?;
        if !path.is_file() {
            return Err(ApiError::new(
                "instruction",
                "The selected file no longer exists",
            ));
        }
        config::write_atomic(&path, content.as_bytes())
            .map_err(|e| ApiError::new("io", e.to_string()))
    }

    pub fn create_instruction(
        &self,
        name: &str,
        content: &str,
    ) -> Result<InstructionList, ApiError> {
        check_content(content)?;
        // Fail before writing, not after, if the list cannot be returned.
        self.load()?;
        let dir = self.instructions_dir();
        fs::create_dir_all(&dir).map_err(|e| ApiError::new("io", e.to_string()))?;
        instructions::create_instruction(&dir, name, content)?;
        self.instructions()
    }

    /// Whether `name` in the folder is the selected file, even through a link.
    fn is_selected(&self, name: &str) -> Result<bool, ApiError> {
        let selected = self.load()?.instruction_file;
        let path = self
            .instructions_dir()
            .join(instructions::plain_name(name)?);
        let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        Ok(real(&selected) == real(&path))
    }

    /// The selection follows the file to its new name.
    pub fn rename_instruction(&self, from: &str, to: &str) -> Result<InstructionList, ApiError> {
        let dir = self.instructions_dir();
        let selected = self.is_selected(from)?;
        let new_name = instructions::rename_instruction(&dir, from, to)?;
        if selected {
            let followed = self.change(|s| {
                s.instruction_file = dir.join(&new_name);
                Ok(())
            });
            if let Err(e) = followed {
                // Put the file back, so that the selection still points at it.
                let _ = fs::rename(
                    dir.join(&new_name),
                    dir.join(instructions::plain_name(from)?),
                );
                return Err(e);
            }
        }
        self.instructions()
    }

    pub fn delete_instruction(&self, name: &str) -> Result<InstructionList, ApiError> {
        if self.is_selected(name)? {
            return Err(ApiError::new(
                "instruction",
                "Select another file before deleting this one",
            ));
        }
        instructions::delete_instruction(&self.instructions_dir(), name)?;
        self.instructions()
    }

    pub fn select_instruction(&self, name: &str) -> Result<InstructionList, ApiError> {
        let path = self.editable_path(Some(name))?;
        self.change(|s| {
            s.instruction_file = path;
            Ok(())
        })?;
        self.instructions()
    }

    /// Writes the built-in text to default.md.
    pub fn reset_default_instruction(&self) -> Result<(), ApiError> {
        let dir = self.instructions_dir();
        let io = |e: std::io::Error| ApiError::new("io", e.to_string());
        fs::create_dir_all(&dir).map_err(io)?;
        config::write_atomic(
            &dir.join(DEFAULT_FILE),
            instructions::default_instruction().as_bytes(),
        )
        .map_err(io)
    }
}

/// A raw `api_key` typed into the file is stored the usual way before anything
/// else, so that switching profiles cannot move it to another one.
fn convert_raw_key(settings: &mut Settings) -> Result<(), ApiError> {
    if let Some(raw) = settings.api_key.take().filter(|k| !k.is_empty()) {
        settings.api_key_encrypted = config::encrypt_api_key(&raw)
            .map_err(|_| ApiError::new("io", "Could not store the key"))?;
        settings.sync_profiles();
    }
    Ok(())
}

/// Replaces the settings with a validated update, keeping each profile's key.
fn apply(update: SettingsUpdate, settings: &mut Settings) {
    let old = std::mem::take(&mut settings.profiles);
    let mut taken: HashSet<String> = old.iter().map(|p| p.id.clone()).collect();
    let mut number = 0;
    let mut active = String::new();
    for input in update.profiles {
        let kept = old.iter().find(|p| p.id == input.id);
        let id = match kept {
            Some(p) => p.id.clone(),
            None => loop {
                number += 1;
                let id = format!("profile-{number}");
                if taken.insert(id.clone()) {
                    break id;
                }
            },
        };
        if input.id == update.active_profile {
            active.clone_from(&id);
        }
        settings.profiles.push(ProviderProfile {
            id,
            name: input.name.trim().to_string(),
            provider: input.provider,
            model: input.model.trim().to_string(),
            api_base_url: non_blank(input.api_base_url.as_deref()),
            api_key_encrypted: kept
                .map(|p| p.api_key_encrypted.clone())
                .unwrap_or_default(),
        });
    }
    settings.activate_profile(&active);
    settings.instruction_file = update.instruction_file;
    settings.hotkey = update.hotkey;
    settings.proxy_url = non_blank(update.proxy_url.as_deref());
    settings.dictation = update.dictation;
    settings.first_run = false;
}

fn hotkey_errors(failures: &[Failure]) -> Vec<FieldError> {
    failures
        .iter()
        .map(|f| {
            let field = match f.role {
                Role::Rewrite => "hotkey",
                Role::Dictation => "dictation.hotkey",
            };
            FieldError::new(field, f.to_string())
        })
        .collect()
}

fn non_blank(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

fn url_error(value: Option<&str>, schemes: &[&str]) -> Option<String> {
    let value = non_blank(value)?;
    match Url::parse(&value) {
        Ok(url) if schemes.contains(&url.scheme()) && url.has_host() => None,
        _ => Some(format!(
            "Enter a full URL starting with {}",
            schemes
                .iter()
                .map(|s| format!("{s}://"))
                .collect::<Vec<_>>()
                .join(" or ")
        )),
    }
}

fn proxy_error(value: Option<&str>) -> Option<String> {
    url_error(value, &["http", "https", "socks5"])
}

fn profile_errors(profile: &ProfileInput) -> Vec<(&'static str, String)> {
    let mut errors = Vec::new();
    if profile.name.trim().is_empty() {
        errors.push(("name", "Enter a name".to_string()));
    }
    if profile.model.trim().is_empty() {
        errors.push(("model", "Enter a model".to_string()));
    }
    if let Some(message) = url_error(profile.api_base_url.as_deref(), &["http", "https"]) {
        errors.push(("api_base_url", message));
    }
    errors
}

fn check_key(key: &str) -> Result<(), ApiError> {
    // It goes into an HTTP header or URL.
    if key.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(ApiError::field(
            "api_key",
            "The key contains spaces or control characters",
        ));
    }
    Ok(())
}

fn check_content(content: &str) -> Result<(), ApiError> {
    if content.trim().is_empty() {
        return Err(ApiError::field("content", "The instruction is empty"));
    }
    if content.len() > MAX_INSTRUCTION_BYTES {
        return Err(ApiError::field("content", "The instruction is too long"));
    }
    Ok(())
}
