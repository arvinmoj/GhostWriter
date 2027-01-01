use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use log;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri_plugin_global_shortcut::Shortcut;
use url::Url;

const CONFIG_DIR: &str = "ghostwriter";
const CONFIG_FILE: &str = "config.json";
const ENCRYPTION_MAGIC: &[u8] = b"GHOSTWRITER_V1";

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct HotkeyConfig {
    pub modifiers: Vec<String>,
    pub key: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self {
                modifiers: vec!["cmd".to_string()],
                key: "r".to_string(),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self {
                modifiers: vec!["ctrl".to_string()],
                key: "r".to_string(),
            }
        }
    }
}

fn default_dictation_hotkey() -> HotkeyConfig {
    HotkeyConfig {
        modifiers: vec!["ctrl".to_string()],
        key: "space".to_string(),
    }
}

fn default_dictation_model() -> String {
    "en-fa".to_string()
}

fn default_dictation_language() -> String {
    "auto".to_string()
}

/// Lets a partial `dictation.hotkey` block fall back to the default per field.
fn deserialize_dictation_hotkey<'de, D>(d: D) -> Result<HotkeyConfig, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    struct Partial {
        modifiers: Option<Vec<String>>,
        key: Option<String>,
    }
    let p = Partial::deserialize(d)?;
    let def = default_dictation_hotkey();
    Ok(HotkeyConfig {
        modifiers: p.modifiers.unwrap_or(def.modifiers),
        key: p.key.unwrap_or(def.key),
    })
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct DictationConfig {
    pub enabled: bool,
    #[serde(deserialize_with = "deserialize_dictation_hotkey")]
    pub hotkey: HotkeyConfig,
    pub model: String,
    pub language: String,
}

impl Default for DictationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            hotkey: default_dictation_hotkey(),
            model: default_dictation_model(),
            language: default_dictation_language(),
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize, Clone, PartialEq)]
pub enum Provider {
    #[default]
    #[serde(rename = "openrouter")]
    OpenRouter,
    #[serde(rename = "google")]
    Google,
}

/// A saved provider configuration. The top-level `provider`, `model`,
/// `api_base_url` and `api_key_encrypted` mirror the active one; the rewrite
/// pipeline reads only those.
#[derive(Debug, Default, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct ProviderProfile {
    pub id: String,
    pub name: String,
    pub provider: Provider,
    pub model: String,
    pub api_base_url: Option<String>,
    pub api_key_encrypted: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Settings {
    #[serde(default)]
    pub api_key_encrypted: String,
    pub api_key: Option<String>,
    pub model: String,
    pub instruction_file: PathBuf,
    pub hotkey: HotkeyConfig,
    pub proxy_url: Option<String>,
    pub api_base_url: Option<String>,
    pub first_run: bool,
    #[serde(default)]
    pub provider: Provider,
    #[serde(default)]
    pub dictation: DictationConfig,
    #[serde(default)]
    pub profiles: Vec<ProviderProfile>,
    #[serde(default)]
    pub active_profile: String,
}

impl Settings {
    /// Makes the profile the active one and mirrors it to the top level.
    /// `false` if there is no such profile.
    pub fn activate_profile(&mut self, id: &str) -> bool {
        let Some(p) = self.profiles.iter().find(|p| p.id == id).cloned() else {
            return false;
        };
        self.active_profile = p.id;
        self.provider = p.provider;
        self.model = p.model;
        self.api_base_url = p.api_base_url;
        self.api_key_encrypted = p.api_key_encrypted;
        true
    }

    /// Copies the top-level values, which win over a hand-edited profile, into
    /// the active profile. Creates a profile if none is active, so that no
    /// other profile is ever overwritten.
    pub(crate) fn sync_profiles(&mut self) {
        for i in 0..self.profiles.len() {
            let id = &self.profiles[i].id;
            if id.is_empty() || self.profiles[..i].iter().any(|p| &p.id == id) {
                self.profiles[i].id = self.unused_profile_id();
            }
        }
        let mut top = ProviderProfile {
            id: String::new(),
            name: String::new(),
            provider: self.provider.clone(),
            model: self.model.clone(),
            api_base_url: self.api_base_url.clone(),
            api_key_encrypted: self.api_key_encrypted.clone(),
        };
        // A profile that already holds the top-level values is the active one,
        // the current one first. Nothing is overwritten then.
        let holds_top = |p: &ProviderProfile| {
            p.provider == top.provider
                && p.model == top.model
                && p.api_base_url == top.api_base_url
                && p.api_key_encrypted == top.api_key_encrypted
        };
        let current = self.profiles.iter().find(|p| p.id == self.active_profile);
        if let Some(same) = current
            .filter(|p| holds_top(p))
            .or_else(|| self.profiles.iter().find(|p| holds_top(p)))
        {
            self.active_profile = same.id.clone();
            return;
        }
        if let Some(active) = self
            .profiles
            .iter_mut()
            .find(|p| p.id == self.active_profile)
        {
            top.id.clone_from(&active.id);
            top.name.clone_from(&active.name);
            *active = top;
            return;
        }
        top.id = self.unused_profile_id();
        top.name = "Default".to_string();
        self.active_profile = top.id.clone();
        self.profiles.push(top);
    }

    fn unused_profile_id(&self) -> String {
        (1..)
            .map(|n| format!("profile-{n}"))
            .find(|id| self.profiles.iter().all(|p| &p.id != id))
            .expect("an unused id")
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            api_key_encrypted: String::new(),
            api_key: None,
            model: "openai/gpt-4o-mini".to_string(),
            instruction_file: default_instruction_path(),
            hotkey: HotkeyConfig::default(),
            proxy_url: None,
            api_base_url: None,
            first_run: true,
            provider: Provider::default(),
            dictation: DictationConfig::default(),
            profiles: Vec::new(),
            active_profile: String::new(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".config")
        .join(CONFIG_DIR)
}

fn config_path() -> PathBuf {
    config_dir().join(CONFIG_FILE)
}

/// Returns the legacy config directory path for backward compatibility
/// On macOS: ~/Library/Application Support/ghostwriter
/// On Linux/Windows: Same as config_dir() for consistency
fn legacy_config_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Library")
            .join("Application Support")
            .join(CONFIG_DIR)
    }
    #[cfg(not(target_os = "macos"))]
    {
        // On non-macOS platforms, legacy and current paths are the same
        config_dir()
    }
}

/// Returns the legacy config file path for backward compatibility
fn legacy_config_path() -> PathBuf {
    legacy_config_dir().join(CONFIG_FILE)
}

/// Migrates settings from legacy location to new XDG location if needed
/// Returns Ok(()) if migration succeeded or wasn't needed
/// Returns Err if migration failed
pub fn migrate_legacy_config_if_needed() -> Result<(), ConfigError> {
    let legacy_path = legacy_config_path();
    let new_path = config_path();

    // Only migrate if legacy file exists and new file doesn't exist
    if legacy_path.exists() && !new_path.exists() {
        // Ensure new config directory exists
        let new_dir = config_dir();
        fs::create_dir_all(&new_dir)?;

        // Copy the file
        fs::copy(&legacy_path, &new_path)?;

        log::info!(
            "Migrated config from {} to {}",
            legacy_path.display(),
            new_path.display()
        );

        // Optionally remove legacy file after successful migration
        // Commenting out for safety - user can manually remove if desired
        // fs::remove_file(&legacy_path)?;
    }

    Ok(())
}

fn default_instruction_path() -> PathBuf {
    config_dir().join("instructions").join("default.md")
}

pub fn load_settings() -> Result<Settings, ConfigError> {
    load_settings_at(&config_path())
}

pub(crate) fn load_settings_at(path: &Path) -> Result<Settings, ConfigError> {
    if !path.exists() {
        let mut default_settings = Settings::default();
        default_settings.sync_profiles();
        save_settings_at(path, &default_settings)?;
        return Ok(default_settings);
    }

    let content = fs::read_to_string(path)?;
    let mut settings = parse_settings(&content)?;
    validate_settings_urls(&mut settings);
    settings.sync_profiles();
    Ok(settings)
}

/// Parses settings JSON. The error carries only the position and category,
/// never serde's message, which can quote values from the file.
fn parse_settings(content: &str) -> Result<Settings, ConfigError> {
    serde_json::from_str(content).map_err(|e| {
        let kind = match e.classify() {
            serde_json::error::Category::Io => "read error",
            serde_json::error::Category::Syntax => "invalid JSON syntax",
            serde_json::error::Category::Data => "unexpected field type or missing field",
            serde_json::error::Category::Eof => "unexpected end of file",
        };
        ConfigError::ParseError(format!(
            "config.json: {} at line {}, column {}",
            kind,
            e.line(),
            e.column()
        ))
    })
}

pub(crate) fn parse_shortcut(hotkey: &HotkeyConfig) -> Result<Shortcut, String> {
    crate::hotkey::hotkey_config_to_shortcut(hotkey)
        .parse::<Shortcut>()
        .map_err(|e| e.to_string())
}

/// Whether dictation is enabled and its hotkey can be used: it must parse and
/// differ from the rewrite hotkey. Leaves `enabled` alone, because startup may
/// save the settings.
pub fn dictation_usable(settings: &Settings) -> bool {
    if !settings.dictation.enabled {
        return false;
    }
    let dictation = match parse_shortcut(&settings.dictation.hotkey) {
        Ok(s) => s,
        Err(e) => {
            log::error!(
                "Dictation disabled: dictation.hotkey is not a valid shortcut ({}). The rewrite hotkey is unaffected.",
                e
            );
            return false;
        }
    };
    if let Ok(rewrite) = parse_shortcut(&settings.hotkey) {
        if rewrite == dictation {
            log::error!(
                "Dictation disabled: dictation.hotkey is the same as the rewrite hotkey. Choose a different key combination."
            );
            return false;
        }
    }
    true
}

/// Result of loading settings at startup.
pub struct StartupSettings {
    pub settings: Settings,
    /// Set when config.json could not be loaded. The file was left untouched.
    pub parse_error: Option<String>,
}

pub fn load_for_startup() -> StartupSettings {
    load_for_startup_at(&config_path())
}

/// Loads settings; on failure runs on defaults for this session and does NOT
/// write them to disk, so a hand-edit typo never destroys the user's config.
pub(crate) fn load_for_startup_at(path: &Path) -> StartupSettings {
    match load_settings_at(path) {
        Ok(settings) => StartupSettings {
            settings,
            parse_error: None,
        },
        Err(e) => StartupSettings {
            settings: Settings::default(),
            parse_error: Some(e.to_string()),
        },
    }
}

pub fn save_settings(settings: &Settings) -> Result<(), ConfigError> {
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    save_settings_at(&config_path(), settings)
}

pub(crate) fn save_settings_at(path: &Path, settings: &Settings) -> Result<(), ConfigError> {
    // Never replace a file the user may be mid-edit on and that we cannot read.
    match fs::read(path) {
        Ok(existing) => {
            let parses = std::str::from_utf8(&existing)
                .ok()
                .map(|c| parse_settings(c).is_ok())
                .unwrap_or(false);
            if !parses {
                return Err(ConfigError::ParseError(
                    "refusing to overwrite config.json that cannot be parsed".to_string(),
                ));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let mut settings = settings.clone();
    settings.sync_profiles();
    let content = serde_json::to_string_pretty(&settings)
        .map_err(|e| ConfigError::SerializeError(e.to_string()))?;
    write_atomic(path, content.as_bytes())?;
    Ok(())
}

/// Replaces `path` in one step, so that a crash or a concurrent read never sees
/// half a file. A symlink is followed and keeps pointing at the new content;
/// an existing file keeps its permissions and a new one is private.
pub(crate) fn write_atomic(path: &Path, content: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let target = match fs::canonicalize(path) {
        Ok(real) => real,
        // A symlink whose target does not exist yet.
        Err(_) => match fs::read_link(path) {
            Ok(link) => path.parent().unwrap_or(Path::new(".")).join(link),
            Err(_) => path.to_path_buf(),
        },
    };
    let temp = target.with_file_name(format!(
        ".ghostwriter-{}-{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let result = options.open(&temp).and_then(|mut file| {
        file.write_all(content)?;
        if let Ok(existing) = fs::metadata(&target) {
            file.set_permissions(existing.permissions())?;
        }
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &target)
    });
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn validate_settings_urls(settings: &mut Settings) {
    if let Some(ref url_str) = settings.api_base_url.clone() {
        match Url::parse(url_str) {
            Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => {}
            Ok(parsed) => {
                log::warn!(
                    "api_base_url has unsupported scheme '{}', must be http or https — ignoring",
                    parsed.scheme()
                );
                settings.api_base_url = None;
            }
            Err(e) => {
                log::warn!(
                    "api_base_url '{}' is not a valid URL: {} — ignoring",
                    url_str,
                    e
                );
                settings.api_base_url = None;
            }
        }
    }

    if let Some(ref url_str) = settings.proxy_url.clone() {
        match Url::parse(url_str) {
            Ok(parsed) if matches!(parsed.scheme(), "http" | "https" | "socks5") => {}
            Ok(parsed) => {
                log::warn!(
                    "proxy_url has unsupported scheme '{}', must be http, https, or socks5 — ignoring",
                    parsed.scheme()
                );
                settings.proxy_url = None;
            }
            Err(e) => {
                log::warn!(
                    "proxy_url '{}' is not a valid URL: {} — ignoring",
                    url_str,
                    e
                );
                settings.proxy_url = None;
            }
        }
    }
}

pub fn encrypt_api_key(api_key: &str) -> Result<String, ConfigError> {
    let machine_key = get_machine_key();
    let encrypted: Vec<u8> = api_key
        .as_bytes()
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ machine_key[i % machine_key.len()])
        .collect();

    let mut result = ENCRYPTION_MAGIC.to_vec();
    result.extend(encrypted);
    Ok(BASE64.encode(&result))
}

pub fn decrypt_api_key(encrypted: &str) -> Result<String, ConfigError> {
    let data = BASE64
        .decode(encrypted)
        .map_err(|e| ConfigError::DecryptionError(e.to_string()))?;

    if data.starts_with(ENCRYPTION_MAGIC) {
        let encrypted_bytes = &data[ENCRYPTION_MAGIC.len()..];
        let machine_key = get_machine_key();
        let decrypted: Vec<u8> = encrypted_bytes
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ machine_key[i % machine_key.len()])
            .collect();
        String::from_utf8(decrypted).map_err(|e| ConfigError::DecryptionError(e.to_string()))
    } else {
        Err(ConfigError::InvalidKeyFormat)
    }
}

fn get_machine_key() -> Vec<u8> {
    let hostname = hostname::get()
        .map(|h| h.to_string_lossy().to_string())
        .unwrap_or_else(|_| "ghostwriter".to_string());
    hostname.as_bytes().to_vec()
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
    #[error("Parse error: {0}")]
    ParseError(String),
    #[error("Serialize error: {0}")]
    SerializeError(String),
    #[error("Encryption error: {0}")]
    EncryptionError(String),
    #[error("Decryption error: {0}")]
    DecryptionError(String),
    #[error("Invalid encrypted key format")]
    InvalidKeyFormat,
}

impl std::fmt::Display for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Settings(provider: {:?}, model: {}, instruction: {:?}, api_base_url: {}, has_raw_key: {})",
            self.provider,
            self.model,
            self.instruction_file,
            self.api_base_url
                .as_deref()
                .unwrap_or("default"),
            self.api_key.is_some()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn temp_config_path() -> (TempDir, PathBuf) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.json");
        (dir, path)
    }

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let key = "sk-or-v1-test123456789";
        let encrypted = encrypt_api_key(key).unwrap();
        let decrypted = decrypt_api_key(&encrypted).unwrap();
        assert_eq!(decrypted, key);
    }

    #[test]
    fn test_encrypt_decrypt_empty_key() {
        let key = "";
        let encrypted = encrypt_api_key(key).unwrap();
        let decrypted = decrypt_api_key(&encrypted).unwrap();
        assert_eq!(decrypted, key);
    }

    #[test]
    fn test_encrypt_decrypt_special_chars() {
        let key = "sk-or-v1-!@#$%^&*()_+-=[]{}|;':\",./<>?`~你好";
        let encrypted = encrypt_api_key(key).unwrap();
        let decrypted = decrypt_api_key(&encrypted).unwrap();
        assert_eq!(decrypted, key);
    }

    #[test]
    fn test_encrypt_output_has_magic_bytes() {
        let key = "test-key";
        let encrypted = encrypt_api_key(key).unwrap();
        let decoded = BASE64.decode(&encrypted).unwrap();
        assert!(decoded.starts_with(ENCRYPTION_MAGIC));
    }

    #[test]
    fn test_decrypt_invalid_base64() {
        let result = decrypt_api_key("not-valid-base64!!!");
        assert!(result.is_err());
        match result {
            Err(ConfigError::DecryptionError(_)) => {}
            _ => panic!("Expected DecryptionError"),
        }
    }

    #[test]
    fn test_decrypt_no_magic_bytes() {
        let encoded = BASE64.encode(b"no-magic-here");
        let result = decrypt_api_key(&encoded);
        assert!(result.is_err());
        match result {
            Err(ConfigError::InvalidKeyFormat) => {}
            _ => panic!("Expected InvalidKeyFormat"),
        }
    }

    #[test]
    fn test_decrypt_empty_string() {
        let result = decrypt_api_key("");
        assert!(result.is_err());
    }

    #[test]
    fn test_settings_default_values() {
        let s = Settings::default();
        assert_eq!(s.model, "openai/gpt-4o-mini");
        assert!(s.first_run);
        assert!(s.api_key_encrypted.is_empty());
        assert!(s.api_key.is_none());
        assert_eq!(s.hotkey.key, "r");
        assert!(s.proxy_url.is_none());
        assert!(s.api_base_url.is_none());
    }

    #[test]
    fn test_settings_default_hotkey_platform() {
        let h = HotkeyConfig::default();
        assert_eq!(h.key, "r");
        #[cfg(target_os = "macos")]
        assert_eq!(h.modifiers, vec!["cmd".to_string()]);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(h.modifiers, vec!["ctrl".to_string()]);
    }

    #[test]
    fn test_settings_serde_roundtrip() {
        let s = Settings {
            api_key_encrypted: "encrypted_value".to_string(),
            api_key: Some("raw_key".to_string()),
            model: "anthropic/claude-3".to_string(),
            instruction_file: PathBuf::from("/tmp/test.md"),
            hotkey: HotkeyConfig {
                modifiers: vec!["alt".to_string()],
                key: "t".to_string(),
            },
            proxy_url: Some("http://proxy:8080".to_string()),
            api_base_url: Some("https://opencode.ai/zen/v1/chat/completions".to_string()),
            first_run: false,
            provider: Provider::OpenRouter,
            dictation: DictationConfig::default(),
            ..Settings::default()
        };

        let json = serde_json::to_string_pretty(&s).unwrap();
        let deserialized: Settings = serde_json::from_str(&json).unwrap();

        assert_eq!(deserialized.model, s.model);
        assert_eq!(deserialized.api_key_encrypted, s.api_key_encrypted);
        assert_eq!(deserialized.api_key, s.api_key);
        assert_eq!(deserialized.instruction_file, s.instruction_file);
        assert_eq!(deserialized.hotkey.key, s.hotkey.key);
        assert_eq!(deserialized.hotkey.modifiers, s.hotkey.modifiers);
        assert_eq!(deserialized.proxy_url, s.proxy_url);
        assert_eq!(deserialized.api_base_url, s.api_base_url);
        assert_eq!(deserialized.first_run, s.first_run);
        assert_eq!(deserialized.provider, Provider::OpenRouter);
    }

    #[test]
    fn test_load_settings_at_missing_file() {
        let (_dir, path) = temp_config_path();
        assert!(!path.exists());

        let result = load_settings_at(&path).unwrap();
        assert!(result.first_run);
        assert!(path.exists());
    }

    #[test]
    fn test_save_and_load_settings_at() {
        let (_dir, path) = temp_config_path();

        let settings = Settings {
            api_key_encrypted: "test_enc".to_string(),
            api_key: None,
            model: "test-model".to_string(),
            instruction_file: PathBuf::from("/tmp/test.md"),
            hotkey: HotkeyConfig::default(),
            proxy_url: None,
            api_base_url: None,
            first_run: false,
            provider: Provider::OpenRouter,
            dictation: DictationConfig::default(),
            ..Settings::default()
        };

        save_settings_at(&path, &settings).unwrap();
        assert!(path.exists());

        let loaded = load_settings_at(&path).unwrap();
        assert_eq!(loaded.model, "test-model");
        assert_eq!(loaded.api_key_encrypted, "test_enc");
        assert!(!loaded.first_run);
    }

    #[test]
    fn test_load_settings_at_invalid_json() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, "this is not json").unwrap();

        let result = load_settings_at(&path);
        assert!(result.is_err());
        match result {
            Err(ConfigError::ParseError(_)) => {}
            _ => panic!("Expected ParseError"),
        }
    }

    #[test]
    fn test_config_dir_format() {
        let dir = config_dir();
        let dir_str = dir.to_string_lossy();
        assert!(dir_str.contains(".config/ghostwriter"));
        assert!(dir.is_absolute());
    }

    #[test]
    fn test_legacy_config_dir_macos() {
        #[cfg(target_os = "macos")]
        {
            let dir = legacy_config_dir();
            let dir_str = dir.to_string_lossy();
            assert!(dir_str.contains("Library/Application Support/ghostwriter"));
            assert!(dir.is_absolute());
        }
        #[cfg(not(target_os = "macos"))]
        {
            // On non-macOS, legacy and current paths should be the same
            let legacy_dir = legacy_config_dir();
            let current_dir = config_dir();
            assert_eq!(legacy_dir, current_dir);
        }
    }

    #[test]
    fn test_display_does_not_leak_key() {
        let s = Settings {
            api_key_encrypted: "secret-key-value".to_string(),
            api_key: None,
            model: "gpt-4".to_string(),
            instruction_file: PathBuf::from("/tmp/test.md"),
            hotkey: HotkeyConfig::default(),
            proxy_url: None,
            api_base_url: None,
            first_run: false,
            provider: Provider::OpenRouter,
            dictation: DictationConfig::default(),
            ..Settings::default()
        };

        let display = s.to_string();
        assert!(display.contains("gpt-4"));
        assert!(display.contains("default"));
        assert!(display.contains("has_raw_key: false"));
        assert!(!display.contains("secret-key-value"));
    }

    #[test]
    fn test_error_display() {
        let err = ConfigError::DecryptionError("bad decrypt".to_string());
        assert_eq!(err.to_string(), "Decryption error: bad decrypt");

        let err = ConfigError::InvalidKeyFormat;
        assert_eq!(err.to_string(), "Invalid encrypted key format");

        let err = ConfigError::ParseError("bad json".to_string());
        assert_eq!(err.to_string(), "Parse error: bad json");
    }

    fn settings_with_urls(api_base_url: Option<&str>, proxy_url: Option<&str>) -> Settings {
        Settings {
            api_base_url: api_base_url.map(str::to_string),
            proxy_url: proxy_url.map(str::to_string),
            ..Settings::default()
        }
    }

    #[test]
    fn test_validate_urls_valid_http_base_url() {
        let mut s = settings_with_urls(Some("http://custom.api/v1/chat"), None);
        validate_settings_urls(&mut s);
        assert_eq!(s.api_base_url.as_deref(), Some("http://custom.api/v1/chat"));
    }

    #[test]
    fn test_validate_urls_valid_https_base_url() {
        let mut s = settings_with_urls(Some("https://openrouter.ai/api/v1/chat/completions"), None);
        validate_settings_urls(&mut s);
        assert!(s.api_base_url.is_some());
    }

    #[test]
    fn test_validate_urls_invalid_scheme_base_url() {
        let mut s = settings_with_urls(Some("ftp://files.example.com/api"), None);
        validate_settings_urls(&mut s);
        assert!(s.api_base_url.is_none());
    }

    #[test]
    fn test_validate_urls_socks5_rejected_for_base_url() {
        let mut s = settings_with_urls(Some("socks5://proxy.example.com:1080"), None);
        validate_settings_urls(&mut s);
        assert!(s.api_base_url.is_none());
    }

    #[test]
    fn test_validate_urls_malformed_base_url() {
        let mut s = settings_with_urls(Some("not a url at all"), None);
        validate_settings_urls(&mut s);
        assert!(s.api_base_url.is_none());
    }

    #[test]
    fn test_validate_urls_empty_string_base_url() {
        let mut s = settings_with_urls(Some(""), None);
        validate_settings_urls(&mut s);
        assert!(s.api_base_url.is_none());
    }

    #[test]
    fn test_validate_urls_valid_http_proxy() {
        let mut s = settings_with_urls(None, Some("http://proxy.example.com:8080"));
        validate_settings_urls(&mut s);
        assert!(s.proxy_url.is_some());
    }

    #[test]
    fn test_validate_urls_valid_https_proxy() {
        let mut s = settings_with_urls(None, Some("https://proxy.example.com:8080"));
        validate_settings_urls(&mut s);
        assert!(s.proxy_url.is_some());
    }

    #[test]
    fn test_validate_urls_valid_socks5_proxy() {
        let mut s = settings_with_urls(None, Some("socks5://proxy.example.com:1080"));
        validate_settings_urls(&mut s);
        assert!(s.proxy_url.is_some());
    }

    #[test]
    fn test_validate_urls_invalid_scheme_proxy() {
        let mut s = settings_with_urls(None, Some("ftp://proxy.example.com"));
        validate_settings_urls(&mut s);
        assert!(s.proxy_url.is_none());
    }

    #[test]
    fn test_validate_urls_malformed_proxy() {
        let mut s = settings_with_urls(None, Some(":::bad:::"));
        validate_settings_urls(&mut s);
        assert!(s.proxy_url.is_none());
    }

    #[test]
    fn test_validate_urls_none_fields_unchanged() {
        let mut s = settings_with_urls(None, None);
        validate_settings_urls(&mut s);
        assert!(s.api_base_url.is_none());
        assert!(s.proxy_url.is_none());
    }

    #[test]
    fn test_load_settings_at_clears_invalid_base_url() {
        let (_dir, path) = temp_config_path();
        let bad = r#"{
            "api_key_encrypted": "",
            "model": "gpt-4",
            "instruction_file": "/tmp/test.md",
            "hotkey": {"modifiers": ["cmd"], "key": "r"},
            "api_base_url": "ftp://bad.scheme/api",
            "first_run": false
        }"#;
        fs::write(&path, bad).unwrap();
        let loaded = load_settings_at(&path).unwrap();
        assert!(loaded.api_base_url.is_none());
    }

    #[test]
    fn test_load_settings_at_clears_invalid_proxy_url() {
        let (_dir, path) = temp_config_path();
        let bad = r#"{
            "api_key_encrypted": "",
            "model": "gpt-4",
            "instruction_file": "/tmp/test.md",
            "hotkey": {"modifiers": ["cmd"], "key": "r"},
            "proxy_url": "not-a-url",
            "first_run": false
        }"#;
        fs::write(&path, bad).unwrap();
        let loaded = load_settings_at(&path).unwrap();
        assert!(loaded.proxy_url.is_none());
    }

    #[test]
    fn test_provider_default_is_openrouter() {
        assert_eq!(Provider::default(), Provider::OpenRouter);
    }

    #[test]
    fn test_provider_serde_roundtrip() {
        let json = r#""openrouter""#;
        let p: Provider = serde_json::from_str(json).unwrap();
        assert_eq!(p, Provider::OpenRouter);

        let json = r#""google""#;
        let p: Provider = serde_json::from_str(json).unwrap();
        assert_eq!(p, Provider::Google);
    }

    #[test]
    fn test_old_config_without_provider_defaults_to_openrouter() {
        let (_dir, path) = temp_config_path();
        let old_json = r#"{
            "api_key_encrypted": "",
            "model": "gpt-4",
            "instruction_file": "/tmp/test.md",
            "hotkey": {"modifiers": ["cmd"], "key": "r"},
            "first_run": false
        }"#;
        fs::write(&path, old_json).unwrap();
        let loaded = load_settings_at(&path).unwrap();
        assert_eq!(loaded.provider, Provider::OpenRouter);
    }

    #[test]
    fn test_provider_google_config_loads_correctly() {
        let (_dir, path) = temp_config_path();
        let json = r#"{
            "api_key_encrypted": "enc_key",
            "model": "gemini-2.0-flash",
            "instruction_file": "/tmp/test.md",
            "hotkey": {"modifiers": ["cmd"], "key": "r"},
            "proxy_url": null,
            "api_base_url": null,
            "first_run": false,
            "provider": "google"
        }"#;
        fs::write(&path, json).unwrap();
        let loaded = load_settings_at(&path).unwrap();
        assert_eq!(loaded.provider, Provider::Google);
        assert_eq!(loaded.model, "gemini-2.0-flash");
    }

    // ---- dictation config ----

    const OLD_CONFIG: &str = r#"{"model":"m","instruction_file":"/tmp/i.md","hotkey":{"modifiers":["ctrl"],"key":"r"},"proxy_url":null,"api_base_url":null,"first_run":false}"#;

    fn config_with_dictation(dictation_json: &str) -> String {
        OLD_CONFIG.replacen(
            "\"first_run\":false",
            &format!("\"first_run\":false,\"dictation\":{dictation_json}"),
            1,
        )
    }

    #[test]
    fn test_old_config_without_dictation_loads_disabled() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, OLD_CONFIG).unwrap();
        let loaded = load_settings_at(&path).unwrap();
        assert!(!loaded.dictation.enabled);
        assert_eq!(loaded.dictation.model, "en-fa");
        assert_eq!(loaded.dictation.language, "auto");
        assert_eq!(loaded.dictation.hotkey.modifiers, vec!["ctrl".to_string()]);
        assert_eq!(loaded.dictation.hotkey.key, "space");
    }

    #[test]
    fn test_partial_dictation_block_gets_defaults() {
        let (_dir, path) = temp_config_path();
        fs::write(
            &path,
            config_with_dictation(r#"{"enabled":true,"language":"fa"}"#),
        )
        .unwrap();
        let loaded = load_settings_at(&path).unwrap();
        assert!(loaded.dictation.enabled);
        assert_eq!(loaded.dictation.language, "fa");
        assert_eq!(loaded.dictation.model, "en-fa");
        assert_eq!(loaded.dictation.hotkey.key, "space");
    }

    #[test]
    fn test_partial_dictation_hotkey_gets_defaults() {
        let (_dir, path) = temp_config_path();
        fs::write(
            &path,
            config_with_dictation(r#"{"enabled":true,"hotkey":{"key":"f9"}}"#),
        )
        .unwrap();
        let loaded = load_settings_at(&path).unwrap();
        assert_eq!(loaded.dictation.hotkey.key, "f9");
        assert_eq!(loaded.dictation.hotkey.modifiers, vec!["ctrl".to_string()]);
    }

    #[test]
    fn test_dictation_roundtrip() {
        let (_dir, path) = temp_config_path();
        let s = Settings {
            first_run: false,
            dictation: DictationConfig {
                enabled: true,
                hotkey: HotkeyConfig {
                    modifiers: vec!["alt".to_string()],
                    key: "d".to_string(),
                },
                model: "fa".to_string(),
                language: "fa".to_string(),
            },
            ..Settings::default()
        };
        save_settings_at(&path, &s).unwrap();
        let loaded = load_settings_at(&path).unwrap();
        assert!(loaded.dictation.enabled);
        assert_eq!(loaded.dictation.hotkey.modifiers, vec!["alt".to_string()]);
        assert_eq!(loaded.dictation.hotkey.key, "d");
        assert_eq!(loaded.dictation.model, "fa");
        assert_eq!(loaded.dictation.language, "fa");
    }

    #[test]
    fn test_default_settings_serialize_dictation_disabled() {
        let v = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(v["dictation"]["enabled"], false);
        assert_eq!(v["dictation"]["model"], "en-fa");
        assert_eq!(v["dictation"]["language"], "auto");
        assert_eq!(v["dictation"]["hotkey"]["key"], "space");
    }

    fn config_with_dictation_hotkey(mods: &str, key: &str) -> String {
        config_with_dictation(&format!(
            r#"{{"enabled":true,"hotkey":{{"modifiers":{mods},"key":"{key}"}}}}"#
        ))
    }

    #[test]
    fn test_unparsable_dictation_hotkey_disables_dictation_only() {
        let (_dir, path) = temp_config_path();
        fs::write(
            &path,
            config_with_dictation_hotkey(r#"["ctrl"]"#, "notakey"),
        )
        .unwrap();
        let loaded = load_settings_at(&path).unwrap();
        assert!(!dictation_usable(&loaded));
        assert_eq!(loaded.hotkey.key, "r");
        assert_eq!(loaded.hotkey.modifiers, vec!["ctrl".to_string()]);

        // Startup saves the settings when it converts a raw API key.
        save_settings_at(&path, &loaded).unwrap();
        assert!(load_settings_at(&path).unwrap().dictation.enabled);
    }

    #[test]
    fn test_dictation_hotkey_equal_to_rewrite_hotkey_disables_dictation() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, config_with_dictation_hotkey(r#"["ctrl"]"#, "r")).unwrap();
        let loaded = load_settings_at(&path).unwrap();
        assert!(!dictation_usable(&loaded));
        assert_eq!(loaded.hotkey.key, "r");
    }

    #[test]
    fn test_dictation_hotkey_equal_ignoring_case_and_order_disables_dictation() {
        let (_dir, path) = temp_config_path();
        let json = OLD_CONFIG
            .replace(r#""modifiers":["ctrl"]"#, r#""modifiers":["ctrl","shift"]"#)
            .replacen(
                "\"first_run\":false",
                r#""first_run":false,"dictation":{"enabled":true,"hotkey":{"modifiers":["Shift","CTRL"],"key":"R"}}"#,
                1,
            );
        fs::write(&path, json).unwrap();
        assert!(!dictation_usable(&load_settings_at(&path).unwrap()));
    }

    #[test]
    fn test_valid_distinct_dictation_hotkey_stays_enabled() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, config_with_dictation_hotkey(r#"["ctrl"]"#, "space")).unwrap();
        assert!(dictation_usable(&load_settings_at(&path).unwrap()));
    }

    // ---- provider profiles ----

    const TWO_PROFILES: &str = r#"{
        "api_key_encrypted": "key-a", "model": "model-a", "api_base_url": null, "provider": "openrouter",
        "instruction_file": "/tmp/i.md", "hotkey": {"modifiers": ["ctrl"], "key": "r"},
        "proxy_url": null, "first_run": false,
        "active_profile": "a",
        "profiles": [
            {"id": "a", "name": "A", "provider": "openrouter", "model": "model-a", "api_base_url": null, "api_key_encrypted": "key-a"},
            {"id": "b", "name": "B", "provider": "google", "model": "model-b", "api_base_url": null, "api_key_encrypted": "key-b"}
        ]
    }"#;

    fn load_str(json: &str) -> Settings {
        let (_dir, path) = temp_config_path();
        fs::write(&path, json).unwrap();
        load_settings_at(&path).unwrap()
    }

    #[test]
    fn test_old_config_loads_as_one_profile() {
        let s = load_str(
            r#"{"api_key_encrypted":"k","model":"m","instruction_file":"/tmp/i.md","hotkey":{"modifiers":["ctrl"],"key":"r"},"api_base_url":"https://x.test/v1","first_run":false,"provider":"google"}"#,
        );
        assert_eq!(s.profiles.len(), 1);
        let p = &s.profiles[0];
        assert_eq!(s.active_profile, p.id);
        assert!(!p.id.is_empty() && !p.name.is_empty());
        assert_eq!(p.provider, Provider::Google);
        assert_eq!(p.model, "m");
        assert_eq!(p.api_base_url.as_deref(), Some("https://x.test/v1"));
        assert_eq!(p.api_key_encrypted, "k");
    }

    #[test]
    fn test_hand_edited_top_level_values_update_the_active_profile_only() {
        let json = TWO_PROFILES
            .replacen(
                r#""model": "model-a", "api_base_url""#,
                r#""model": "edited", "api_base_url""#,
                1,
            )
            .replacen(
                r#""api_key_encrypted": "key-a", "model""#,
                r#""api_key_encrypted": "", "model""#,
                1,
            );
        let s = load_str(&json);
        assert_eq!(s.model, "edited");
        assert_eq!(s.profiles[0].model, "edited");
        assert_eq!(s.profiles[0].api_key_encrypted, "");
        assert_eq!(s.profiles[1].model, "model-b");
        assert_eq!(s.profiles[1].api_key_encrypted, "key-b");
    }

    #[test]
    fn test_unknown_active_profile_adds_one_instead_of_overwriting_another() {
        let json = TWO_PROFILES
            .replace(r#""active_profile": "a""#, r#""active_profile": "gone""#)
            .replacen(
                r#""model": "model-a", "api_base_url""#,
                r#""model": "other", "api_base_url""#,
                1,
            );
        let s = load_str(&json);
        assert_eq!(s.profiles.len(), 3);
        assert_eq!(s.profiles[0].model, "model-a");
        assert_eq!(s.profiles[1].model, "model-b");
        let active = s
            .profiles
            .iter()
            .find(|p| p.id == s.active_profile)
            .unwrap();
        assert_eq!(active.model, "other");
    }

    #[test]
    fn test_switching_profiles_mirrors_the_chosen_one_and_survives_a_reload() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, TWO_PROFILES).unwrap();
        let mut s = load_settings_at(&path).unwrap();
        assert!(s.activate_profile("b"));
        assert_eq!(s.model, "model-b");
        assert_eq!(s.api_key_encrypted, "key-b");
        assert_eq!(s.provider, Provider::Google);
        save_settings_at(&path, &s).unwrap();
        let mut s = load_settings_at(&path).unwrap();
        assert_eq!(s.active_profile, "b");
        assert_eq!(s.profiles[0].model, "model-a");
        assert_eq!(s.profiles[0].api_key_encrypted, "key-a");
        assert!(!s.activate_profile("nope"));
        assert_eq!(s.model, "model-b");
    }

    #[test]
    fn test_deleting_the_active_profile_leaves_the_others_intact() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, TWO_PROFILES).unwrap();
        let mut s = load_settings_at(&path).unwrap();
        s.profiles.retain(|p| p.id != "a");
        assert!(s.activate_profile("b"));
        save_settings_at(&path, &s).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("key-a"));
        let s = load_settings_at(&path).unwrap();
        assert_eq!(s.profiles.len(), 1);
        assert_eq!(s.api_key_encrypted, "key-b");
    }

    #[test]
    fn test_hand_editing_only_the_active_profile_id_keeps_both_keys() {
        let s =
            load_str(&TWO_PROFILES.replace(r#""active_profile": "a""#, r#""active_profile": "b""#));
        assert_eq!(s.active_profile, "a", "the top-level values win");
        assert_eq!(s.profiles[1].model, "model-b");
        assert_eq!(s.profiles[1].api_key_encrypted, "key-b");
    }

    #[test]
    fn test_saving_a_changed_top_level_value_updates_the_active_profile() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, TWO_PROFILES).unwrap();
        let mut s = load_settings_at(&path).unwrap();
        s.api_key_encrypted = "converted".to_string();
        save_settings_at(&path, &s).unwrap();
        let v: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["profiles"][0]["api_key_encrypted"], "converted");
        assert_eq!(v["profiles"][1]["api_key_encrypted"], "key-b");
    }

    // ---- atomic save ----

    #[cfg(unix)]
    #[test]
    fn test_save_replaces_the_file_instead_of_rewriting_it_in_place() {
        use std::io::Read;
        let (dir, path) = temp_config_path();
        fs::write(&path, OLD_CONFIG).unwrap();
        let mut reader = fs::File::open(&path).unwrap();
        save_settings_at(&path, &Settings::default()).unwrap();
        let mut seen = String::new();
        reader.read_to_string(&mut seen).unwrap();
        assert_eq!(seen, OLD_CONFIG, "an open reader saw a partial write");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "temp left");
    }

    #[cfg(unix)]
    #[test]
    fn test_save_keeps_a_symlinked_config_and_its_permissions() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let (dir, path) = temp_config_path();
        let real = dir.path().join("dotfiles.json");
        fs::write(&real, OLD_CONFIG).unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
        symlink(&real, &path).unwrap();
        save_settings_at(&path, &Settings::default()).unwrap();
        assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
        assert!(fs::read_to_string(&real).unwrap().contains("gpt-4o-mini"));
        let mode = fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
    }

    #[cfg(unix)]
    #[test]
    fn test_save_refuses_to_replace_a_config_it_cannot_read() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, path) = temp_config_path();
        fs::write(&path, OLD_CONFIG).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&path).is_ok() {
            return; // root reads it anyway
        }
        assert!(save_settings_at(&path, &Settings::default()).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), OLD_CONFIG);
    }

    // ---- an unparsable config must never be overwritten ----

    const BROKEN: &str = "{ \"model\": \"secret-model-xyz\", \"hotkey\": oops }";

    #[test]
    fn test_unparsable_config_is_left_byte_identical_on_load() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, BROKEN).unwrap();
        assert!(matches!(
            load_settings_at(&path),
            Err(ConfigError::ParseError(_))
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), BROKEN);
    }

    #[test]
    fn test_parse_error_does_not_include_file_contents() {
        let (_dir, path) = temp_config_path();
        fs::write(
            &path,
            OLD_CONFIG.replace("\"first_run\":false", "\"first_run\":\"sk-secret-value\""),
        )
        .unwrap();
        let msg = load_settings_at(&path).unwrap_err().to_string();
        assert!(!msg.contains("sk-secret-value"), "leaked: {msg}");
        assert!(msg.contains("line 1"), "{msg}");
    }

    #[test]
    fn test_save_refuses_to_overwrite_unparsable_config() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, BROKEN).unwrap();
        assert!(save_settings_at(&path, &Settings::default()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), BROKEN);
    }

    #[test]
    fn test_save_still_overwrites_valid_config() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, OLD_CONFIG).unwrap();
        let s = Settings {
            model: "changed".to_string(),
            ..Settings::default()
        };
        save_settings_at(&path, &s).unwrap();
        assert_eq!(load_settings_at(&path).unwrap().model, "changed");
    }

    #[test]
    fn test_startup_with_unparsable_config_uses_defaults_and_keeps_file() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, BROKEN).unwrap();
        let startup = load_for_startup_at(&path);
        assert!(startup.settings.first_run);
        assert!(!startup.settings.dictation.enabled);
        let err = startup.parse_error.expect("parse error reported");
        assert!(!err.contains("secret-model-xyz"));
        assert_eq!(fs::read_to_string(&path).unwrap(), BROKEN);
    }

    #[test]
    fn test_startup_raw_key_save_cannot_overwrite_unparsable_config() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, BROKEN).unwrap();
        let mut startup = load_for_startup_at(&path);
        startup.settings.api_key = Some("raw".to_string());
        assert!(save_settings_at(&path, &startup.settings).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), BROKEN);
    }

    #[test]
    fn test_startup_with_missing_file_creates_defaults_as_before() {
        let (_dir, path) = temp_config_path();
        let startup = load_for_startup_at(&path);
        assert!(startup.parse_error.is_none());
        assert!(startup.settings.first_run);
        assert!(path.exists());
    }

    #[test]
    fn test_startup_with_valid_config_loads_it() {
        let (_dir, path) = temp_config_path();
        fs::write(&path, OLD_CONFIG).unwrap();
        let startup = load_for_startup_at(&path);
        assert!(startup.parse_error.is_none());
        assert_eq!(startup.settings.model, "m");
    }
}
