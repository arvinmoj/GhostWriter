pub mod about;
pub mod api;
#[cfg(feature = "dictation")]
pub mod audio;
pub mod clipboard;
pub mod commands;
pub mod config;
#[cfg(feature = "dictation")]
pub mod dictation;
#[cfg(feature = "dictation")]
pub mod hold_to_talk;
pub mod hotkey;
#[cfg(feature = "dictation")]
mod insert;
pub mod instructions;
pub mod languages;
pub mod live;
#[cfg(test)]
mod mock;
pub mod notify;
pub mod settings;
pub mod tray;
pub mod window;

use std::fs;
use std::sync::Arc;
use tauri::Manager;

/// Log filters used when `RUST_LOG` is not set. The PulseAudio client logs an
/// error, "Client disconnected", each time the microphone is closed normally.
/// Real microphone failures are reported by `audio`.
const DEFAULT_LOG: &str = "info,pulseaudio::client::reactor=off";

/// A logger for `RUST_LOG`-style filters, except that enigo is always limited
/// to warnings: at debug level it logs the text it types.
fn logger(filters: &str) -> env_logger::Builder {
    let filters: Vec<&str> = filters
        .split(',')
        .filter(|f| !f.trim().starts_with("enigo"))
        .collect();
    let mut builder = env_logger::Builder::new();
    builder
        .parse_filters(&filters.join(","))
        .filter_module("enigo", log::LevelFilter::Warn)
        .format_timestamp_millis();
    builder
}

#[cfg(test)]
mod tests {
    use log::{Level, Log, Metadata};

    #[test]
    fn debug_logging_leaves_out_enigo_which_logs_the_text_it_types() {
        for filters in ["debug", "enigo=trace", "enigo::platform=debug,debug"] {
            let logger = super::logger(filters).build();
            let enabled = |target, level| {
                logger.enabled(&Metadata::builder().target(target).level(level).build())
            };
            assert!(!enabled("enigo", Level::Debug), "{filters}");
            assert!(!enabled("enigo::platform", Level::Debug), "{filters}");
        }
        let logger = super::logger("debug").build();
        let own = Metadata::builder()
            .target("ghostwriter_lib")
            .level(Level::Debug)
            .build();
        assert!(logger.enabled(&own));
    }

    #[test]
    fn default_logging_hides_only_the_pulseaudio_reactor() {
        let enabled = |filters, target, level| {
            let metadata = Metadata::builder().target(target).level(level).build();
            super::logger(filters).build().enabled(&metadata)
        };
        let reactor = "pulseaudio::client::reactor";
        assert!(!enabled(super::DEFAULT_LOG, reactor, Level::Error));
        assert!(enabled(
            super::DEFAULT_LOG,
            "pulseaudio::client",
            Level::Error
        ));
        assert!(enabled(
            super::DEFAULT_LOG,
            "ghostwriter_lib::audio",
            Level::Info
        ));
        assert!(enabled("info", reactor, Level::Error));
    }
}

pub fn run() {
    logger(&std::env::var("RUST_LOG").unwrap_or_else(|_| DEFAULT_LOG.into())).init();

    log::info!("Starting GhostWriter v{}", env!("CARGO_PKG_VERSION"));

    commands::register(tauri::Builder::default())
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

            if let Err(e) = tray::create_tray(app) {
                log::error!("Failed to create tray: {}", e);
            }

            let live = Arc::new(live::for_app(app.handle()));
            // Failures are logged and shown; startup goes on.
            live.start(&_settings);
            let mut ctx = commands::app_ctx(app);
            ctx.live = Some(live.clone());
            // What a crash during a download left behind.
            ctx.remove_leftover_downloads();
            app.manage(live);
            app.manage(ctx);

            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            log::info!("GhostWriter initialized successfully");
            Ok(())
        })
        .on_window_event(live::on_window_event)
        .on_window_event(window::on_window_event)
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            log::error!("GhostWriter fatal error: {}", e);
            std::process::exit(1);
        })
        .run(|app, event| match event {
            // Closing the settings window must leave the tray and hotkeys.
            tauri::RunEvent::ExitRequested { code, api, .. } => {
                if window::keeps_running(code) {
                    api.prevent_exit();
                }
            }
            // Quitting cancels a download.
            tauri::RunEvent::Exit => {
                if let Some(ctx) = app.try_state::<settings::Ctx>() {
                    ctx.stop_download();
                }
            }
            _ => {}
        });
}
