pub mod about;
pub mod api;
#[cfg(feature = "dictation")]
pub mod audio;
pub mod clipboard;
pub mod config;
#[cfg(feature = "dictation")]
pub mod dictation;
pub mod hotkey;
pub mod instructions;
pub mod notify;
pub mod tray;

use std::fs;

pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp_millis()
        .init();

    log::info!("Starting GhostWriter v{}", env!("CARGO_PKG_VERSION"));

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let config_dir = config::config_dir();

            if let Err(e) = fs::create_dir_all(&config_dir) {
                log::error!("Failed to create config directory: {}", e);
            }

            if let Err(e) = instructions::ensure_default_instruction(&config_dir) {
                log::error!("Failed to create default instruction: {}", e);
            }

            if let Err(e) = instructions::create_sample_instructions(&config_dir) {
                log::error!("Failed to create sample instructions: {}", e);
            }

            // Migrate legacy config if needed before loading settings
            if let Err(e) = config::migrate_legacy_config_if_needed() {
                log::warn!("Failed to migrate legacy config: {}", e);
            }
            let startup = config::load_for_startup();
            let mut _settings = startup.settings;
            match startup.parse_error {
                None => log::info!("Loaded settings: model={}", _settings.model),
                Some(err) => {
                    log::error!(
                        "Could not load config.json, running on defaults for this session; the file was left unchanged: {}",
                        err
                    );
                    notify::error(
                        app.handle(),
                        "GhostWriter config error",
                        &format!(
                            "{}. Using defaults this session; your config file was not changed. Fix it and restart.",
                            err
                        ),
                    );
                }
            }

            // Auto-encrypt raw API key if present, then clear it
            if let Some(ref raw_key) = _settings.api_key.clone() {
                if !raw_key.is_empty() {
                    log::info!("Encrypting raw API key from config");
                    match config::encrypt_api_key(raw_key) {
                        Ok(encrypted) => {
                            _settings.api_key_encrypted = encrypted;
                            _settings.api_key = None;
                            if let Err(e) = config::save_settings(&_settings) {
                                log::error!("Failed to save encrypted key: {}", e);
                            } else {
                                log::info!("API key encrypted and raw key cleared");
                            }
                        }
                        Err(e) => log::error!("Failed to encrypt API key: {}", e),
                    }
                }
            }

            if let Err(e) = hotkey::init(app.handle(), &_settings) {
                log::error!("Failed to initialize hotkey: {}", e);
            }

            if let Err(e) = tray::create_tray(app) {
                log::error!("Failed to create tray: {}", e);
            }

            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            log::info!("GhostWriter initialized successfully");
            Ok(())
        })
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            log::error!("GhostWriter fatal error: {}", e);
            std::process::exit(1);
        });
}
