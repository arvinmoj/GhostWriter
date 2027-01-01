//! Real hotkey registration, key presses and engine swaps on a private X
//! display (Linux). Run it only through scripts/test-hotkeys-e2e.sh; anywhere
//! else it does nothing.

#[cfg(all(target_os = "linux", feature = "dictation"))]
fn main() {
    let private = std::env::var("GHOSTWRITER_HOTKEY_E2E").ok();
    if private.is_none() || private != std::env::var("XDG_RUNTIME_DIR").ok() {
        println!("hotkeys_e2e skipped: run scripts/test-hotkeys-e2e.sh");
        return;
    }
    std::process::exit(e2e::run());
}

#[cfg(not(all(target_os = "linux", feature = "dictation")))]
fn main() {}

#[cfg(all(target_os = "linux", feature = "dictation"))]
mod e2e {
    use ghostwriter_lib::settings::{ApiError, Ctx, SettingsUpdate, SettingsView};
    use ghostwriter_lib::{commands, config, live};
    use serde_json::{json, Value};
    use std::fs;
    use std::path::Path;
    use std::process::Command;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};
    use tauri::Manager;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, GrabMode, ModMask};
    use x11rb::rust_connection::RustConnection;

    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

    struct Capture;

    impl log::Log for Capture {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            metadata.level() <= log::Level::Info && metadata.target().starts_with("ghostwriter")
        }
        fn log(&self, record: &log::Record) {
            if self.enabled(record.metadata()) {
                println!("     | {}", record.args());
                LOG.lock().unwrap().push(record.args().to_string());
            }
        }
        fn flush(&self) {}
    }

    fn logged(text: &str) -> usize {
        LOG.lock()
            .unwrap()
            .iter()
            .filter(|l| l.contains(text))
            .count()
    }

    fn wait(condition: impl Fn() -> bool) -> bool {
        let started = Instant::now();
        while !condition() && started.elapsed() < Duration::from_secs(20) {
            thread::sleep(Duration::from_millis(20));
        }
        condition()
    }

    fn check(failures: &mut u32, name: &str, ok: bool) {
        println!("{} {name}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            *failures += 1;
        }
    }

    fn xdotool(args: &[&str]) {
        assert!(Command::new("xdotool")
            .args(args)
            .status()
            .unwrap()
            .success());
        thread::sleep(Duration::from_millis(150));
    }

    /// Another X client, which can own shortcuts.
    struct OtherApp {
        conn: RustConnection,
        root: u32,
    }

    impl OtherApp {
        fn new() -> Self {
            let (conn, screen) = x11rb::connect(None).unwrap();
            let root = conn.setup().roots[screen].root;
            Self { conn, root }
        }

        fn keycode(&self, keysym: u32) -> u8 {
            let setup = self.conn.setup();
            let (first, last) = (setup.min_keycode, setup.max_keycode);
            let map = self
                .conn
                .get_keyboard_mapping(first, last - first + 1)
                .unwrap()
                .reply()
                .unwrap();
            let per = map.keysyms_per_keycode as usize;
            let index = map.keysyms.chunks(per).position(|s| s.contains(&keysym));
            first + index.expect("no such key") as u8
        }

        /// Takes the shortcut; `false` if someone else holds it.
        fn grab(&self, mods: ModMask, keysym: u32) -> bool {
            self.conn
                .grab_key(
                    false,
                    self.root,
                    mods,
                    self.keycode(keysym),
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .unwrap()
                .check()
                .is_ok()
        }

        fn ungrab(&self, mods: ModMask, keysym: u32) {
            let code = self.keycode(keysym);
            self.conn
                .ungrab_key(code, self.root, mods)
                .unwrap()
                .check()
                .unwrap();
        }
    }

    /// Whether some other client, the app, holds the shortcut.
    fn held(mods: ModMask, keysym: u32) -> bool {
        let probe = OtherApp::new();
        let free = probe.grab(mods, keysym);
        if free {
            probe.ungrab(mods, keysym);
        }
        !free
    }

    const R: u32 = 0x72;
    const G: u32 = 0x67;
    const J: u32 = 0x6a;
    const SPACE: u32 = 0x20;

    fn ctrl() -> ModMask {
        ModMask::CONTROL
    }

    fn alt() -> ModMask {
        ModMask::M1
    }

    fn key(modifier: &str, key: &str) -> Value {
        json!({"modifiers": [modifier], "key": key})
    }

    fn save(ctx: &Ctx, change: impl FnOnce(&mut Value)) -> Result<SettingsView, ApiError> {
        let mut view = serde_json::to_value(ctx.view()).unwrap();
        change(&mut view);
        let update: SettingsUpdate = serde_json::from_value(view).unwrap();
        ctx.save(update)
    }

    fn rewrite_fires(shortcut: &str) -> bool {
        let before = logged("[STEP 1] Hotkey triggered");
        xdotool(&["key", shortcut]);
        let fired = wait(|| logged("[STEP 1] Hotkey triggered") > before);
        // Let the pipeline, which finds nothing to rewrite, finish.
        thread::sleep(Duration::from_millis(1000));
        fired
    }

    fn scenario(ctx: Ctx, app: tauri::AppHandle) -> u32 {
        let mut n = 0;
        let f = &mut n;
        let config_file = ctx.config_dir.join("config.json");
        let file = || fs::read_to_string(&config_file).unwrap();
        let other = OtherApp::new();

        check(f, "startup registers ctrl+r", held(ctrl(), R));
        check(f, "  and not the disabled dictation", !held(ctrl(), SPACE));

        save(&ctx, |v| v["dictation"]["enabled"] = json!(true)).unwrap();
        check(f, "enabling dictation registers it", held(ctrl(), SPACE));
        check(
            f,
            "  and loads the engine",
            wait(|| logged("Dictation models loaded") == 1),
        );
        check(f, "ctrl+r starts a rewrite", rewrite_fires("ctrl+r"));

        assert!(other.grab(alt(), G));
        let before = file();
        let error = save(&ctx, |v| v["hotkey"] = key("alt", "g")).unwrap_err();
        println!("     {}", error.fields[0].message);
        check(
            f,
            "a taken hotkey is an error on its field",
            error.fields[0].field == "hotkey"
                && error.fields[0].message.contains("alt+g")
                && error.fields[0].message.contains("another app"),
        );
        check(f, "  nothing is written", file() == before);
        check(
            f,
            "  and the old hotkeys still work",
            held(ctrl(), SPACE) && rewrite_fires("ctrl+r"),
        );
        other.ungrab(alt(), G);

        let registrations = logged("hotkey registered");
        save(&ctx, |v| {
            v["hotkey"] = key("ctrl", "space");
            v["dictation"]["hotkey"] = key("ctrl", "r");
        })
        .unwrap();
        check(
            f,
            "the two hotkeys swap",
            logged("hotkey registered") == registrations + 2
                && held(ctrl(), R)
                && held(ctrl(), SPACE),
        );
        check(f, "  ctrl+space now rewrites", rewrite_fires("ctrl+space"));
        check(
            f,
            "  without reloading the engine",
            logged("Dictation models loaded") == 1,
        );

        // Hold the dictation key, then change the hotkeys and the language.
        let opened = logged("Microphone open");
        xdotool(&["keydown", "ctrl", "keydown", "r"]);
        check(
            f,
            "ctrl+r now records",
            wait(|| logged("Microphone open") > opened),
        );
        check(
            f,
            "  suspending is refused meanwhile",
            ctx.suspend_hotkeys().is_err(),
        );
        let before = file();
        let saving = {
            let ctx = ctx.clone();
            thread::spawn(move || {
                save(&ctx, |v| {
                    v["hotkey"] = key("alt", "j");
                    v["dictation"]["language"] = json!("fa");
                })
                .map(drop)
            })
        };
        thread::sleep(Duration::from_millis(1500));
        check(
            f,
            "  a save waits for the recording",
            !saving.is_finished() && file() == before && !held(alt(), J),
        );
        let transcribed = logged("Transcribed");
        xdotool(&["keyup", "r", "keyup", "ctrl"]);
        check(
            f,
            "  the save then succeeds",
            saving.join().unwrap().is_ok(),
        );
        check(
            f,
            "  the recording was transcribed whole",
            wait(|| logged("Transcribed") > transcribed),
        );
        check(f, "  the new hotkey is registered", held(alt(), J));
        check(
            f,
            "  the old engine is freed and the new one loaded",
            wait(|| {
                logged("Dictation models unloaded") == 1 && logged("Dictation models loaded") == 2
            }),
        );
        check(f, "  and nothing is left busy", rewrite_fires("alt+j"));

        let registrations = logged("hotkey registered");
        save(&ctx, |v| v["dictation"]["language"] = json!("en")).unwrap();
        check(
            f,
            "a language change registers nothing",
            logged("hotkey registered") == registrations,
        );
        check(
            f,
            "  but swaps the engine",
            wait(|| {
                logged("Dictation models unloaded") == 2 && logged("Dictation models loaded") == 3
            }),
        );
        save(&ctx, |v| v["proxy_url"] = json!("http://127.0.0.1:9")).unwrap();
        check(
            f,
            "an unrelated change touches neither",
            logged("hotkey registered") == registrations && logged("Dictation models loaded") == 3,
        );

        ctx.suspend_hotkeys().unwrap();
        check(f, "suspend frees both", !held(alt(), J) && !held(ctrl(), R));
        ctx.resume_hotkeys().unwrap();
        check(
            f,
            "resume brings both back",
            held(alt(), J) && held(ctrl(), R),
        );
        check(f, "  and they work", rewrite_fires("alt+j"));

        let lease = Duration::from_millis(ctx.suspend_hotkeys().unwrap().lease_ms);
        thread::sleep(lease + Duration::from_secs(1));
        check(
            f,
            "a silent page gets them back after the lease",
            held(alt(), J) && held(ctrl(), R),
        );

        ctx.suspend_hotkeys().unwrap();
        let window = tauri::WebviewWindowBuilder::new(&app, "settings", Default::default())
            .build()
            .unwrap();
        thread::sleep(Duration::from_millis(500));
        ctx.suspend_hotkeys().unwrap();
        window.destroy().unwrap();
        thread::sleep(Duration::from_secs(1));
        check(
            f,
            "closing the settings window resumes them",
            held(alt(), J) && held(ctrl(), R),
        );
        ctx.resume_hotkeys().unwrap();

        ctx.suspend_hotkeys().unwrap();
        assert!(other.grab(alt(), J));
        let error = ctx.resume_hotkeys().unwrap_err();
        check(
            f,
            "a hotkey lost while suspended is reported",
            error.code == "hotkey" && error.fields[0].message.contains("alt+j"),
        );
        other.ungrab(alt(), J);

        save(&ctx, |v| v["dictation"]["enabled"] = json!(false)).unwrap();
        check(f, "the next save registers it again", held(alt(), J));
        check(f, "disabling dictation frees its hotkey", !held(ctrl(), R));
        check(
            f,
            "  and its engine",
            wait(|| logged("Dictation models unloaded") == 3),
        );
        n
    }

    pub fn run() -> i32 {
        log::set_logger(&Capture).unwrap();
        log::set_max_level(log::LevelFilter::Info);
        let display = std::env::var("DISPLAY").unwrap();
        assert!(![":0", ":21"].contains(&display.as_str()));
        let home = std::env::var("HOME").unwrap();
        assert!(home.contains("ghostwriter-audio."), "HOME is not private");

        let dir = config::config_dir();
        fs::create_dir_all(dir.join("instructions")).unwrap();
        fs::write(dir.join("instructions/default.md"), "improve").unwrap();
        let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("models");
        std::os::unix::fs::symlink(models, dir.join("models")).unwrap();
        let initial = json!({
            "model": "m",
            "instruction_file": dir.join("instructions/default.md"),
            "hotkey": key("ctrl", "r"),
            "proxy_url": null,
            "api_base_url": null,
            "first_run": false
        });
        fs::write(dir.join("config.json"), initial.to_string()).unwrap();

        let failed = Arc::new(Mutex::new(1));
        let result = failed.clone();
        let app = tauri::Builder::default()
            .any_thread()
            .plugin(tauri_plugin_global_shortcut::Builder::new().build())
            .plugin(tauri_plugin_notification::init())
            .on_window_event(live::on_window_event)
            .setup(move |app| {
                let live = Arc::new(live::for_app(app.handle()));
                let settings = config::load_settings().unwrap();
                assert!(live.start(&settings).is_empty());
                let mut ctx = commands::app_ctx(app);
                ctx.live = Some(live.clone());
                app.manage(live);
                let handle = app.handle().clone();
                thread::spawn(move || {
                    let window_app = handle.clone();
                    let run = std::panic::AssertUnwindSafe(|| scenario(ctx, window_app));
                    *result.lock().unwrap() = std::panic::catch_unwind(run).unwrap_or(1);
                    handle.exit(0);
                });
                Ok(())
            })
            .build(tauri::generate_context!())
            .unwrap();
        app.run_return(|_, event| {
            // There is no window; only `exit` ends the loop.
            if let tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
        let failed = *failed.lock().unwrap();
        println!("{failed} failed");
        i32::from(failed != 0)
    }
}
