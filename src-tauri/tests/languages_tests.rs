//! Listing, choosing, downloading and removing dictation languages. The
//! catalogue is made up, the server is local and the "packs" are text files
//! holding their own language codes, so nothing here reaches Hugging Face.
#![cfg(feature = "dictation")]

use ghostwriter_lib::languages::{Catalogue, Downloads, Options, Status};
use ghostwriter_lib::live::{Keys, Live, Role, Speech};
use ghostwriter_lib::settings::Ctx;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use tauri_plugin_global_shortcut::Shortcut;
use tempfile::TempDir;

/// Nothing listens here.
const NOWHERE: &str = "http://127.0.0.1:1";

/// Records the engines that were started.
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Vec<String>>>);

impl Keys for Fake {
    fn register(&mut self, _role: Role, _shortcut: Shortcut) -> Result<(), String> {
        Ok(())
    }
    fn unregister(&mut self, _shortcut: Shortcut) -> Result<(), String> {
        Ok(())
    }
}

impl Speech for Fake {
    fn start(&mut self, model: &str, language: &str) {
        self.0.lock().unwrap().push(format!("{model} {language}"));
    }
    fn stop(&mut self) {
        self.0.lock().unwrap().push("stop".into());
    }
}

/// A "pack" holds its codes, such as "PACK:fr,de"; anything else is broken.
fn probe(path: &Path, _dirs: &[PathBuf]) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let codes = text
        .strip_prefix("PACK:")
        .ok_or("not a pack")?
        .split_whitespace()
        .next()
        .unwrap_or_default();
    Ok(codes.split(',').map(str::to_string).collect())
}

const PREFERRED: [(&str, &str); 6] = [
    ("en", "en-fa"),
    ("fa", "en-fa"),
    ("fr", "fr-de"),
    ("de", "fr-de"),
    ("sv", "sv"),
    ("it", "it"),
];

/// What a pack holds before compression.
fn content(codes: &str) -> Vec<u8> {
    // Noise, so that the compressed file is large enough to arrive in parts.
    let mut x = 1u32;
    let noise: String = (0..200_000)
        .map(|_| {
            x = x.wrapping_mul(1103515245).wrapping_add(12345);
            char::from(b'a' + ((x >> 16) % 26) as u8)
        })
        .collect();
    format!("PACK:{codes} {noise}").into_bytes()
}

fn gzip(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn sha(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn catalogue(base: &str) -> Catalogue {
    let pack = |name: &str, codes: &str| {
        let plain = content(codes);
        let gz = gzip(&plain);
        json!({
            "name": name, "url": format!("{base}/{name}.tzf.gz"),
            "gz_size": gz.len(), "gz_sha256": sha(&gz), "size": plain.len(), "sha256": sha(&plain),
            "languages": codes.split(',').collect::<Vec<_>>(),
        })
    };
    let languages: Vec<Value> = PREFERRED
        .iter()
        .map(|(code, pack)| json!({"code": code, "name": code.to_uppercase(), "pack": pack}))
        .collect();
    serde_json::from_value(json!({
        "packs": [pack("en-fa", "en,fa"), pack("fr-de", "fr,de"), pack("sv", "sv"), pack("it", "it")],
        "languages": languages,
    }))
    .unwrap()
}

fn options(base: &str) -> Options {
    Options {
        catalogue: catalogue(base),
        probe: Arc::new(probe),
        insecure_origin: Some(base.to_string()),
        system_proxy: false,
        stall: Duration::from_secs(60),
        create: None,
        on_stage: None,
    }
}

struct Fixture {
    root: TempDir,
    ctx: Ctx,
    engines: Fake,
    busy: &'static AtomicBool,
}

impl Fixture {
    fn new() -> Self {
        Self::with(options(NOWHERE), json!({"enabled": true}))
    }

    fn with(options: Options, dictation: Value) -> Self {
        let root = TempDir::new().unwrap();
        let dir = root.path().join("ghostwriter");
        let bundled = root.path().join("bundled");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&bundled).unwrap();
        fs::write(bundled.join("en-fa.tzf"), content("en,fa")).unwrap();
        let config = json!({
            "model": "m",
            "instruction_file": dir.join("default.md"),
            "hotkey": {"modifiers": ["ctrl"], "key": "r"},
            "proxy_url": null,
            "api_base_url": "not a url",
            "api_key": "raw-test-key",
            "first_run": false,
            "unknown_field": [1, 2],
            "dictation": dictation,
        });
        fs::write(dir.join("config.json"), config.to_string()).unwrap();
        let engines = Fake::default();
        let busy: &'static AtomicBool = Box::leak(Box::default());
        let live = Live::new(Box::new(engines.clone()), Box::new(engines.clone()), busy)
            .with_timing(Duration::from_secs(5), Duration::from_millis(300));
        live.start(&serde_json::from_value(config).unwrap());
        engines.0.lock().unwrap().clear();
        let mut ctx = Ctx::new(dir.clone(), vec![dir.join("models"), bundled]);
        ctx.live = Some(Arc::new(live));
        ctx.downloads = Arc::new(Downloads::new(options));
        Self {
            root,
            ctx,
            engines,
            busy,
        }
    }

    fn models(&self) -> PathBuf {
        self.root.path().join("ghostwriter/models")
    }

    fn add_by_hand(&self, name: &str, codes: &str) {
        fs::create_dir_all(self.models()).unwrap();
        fs::write(self.models().join(format!("{name}.tzf")), content(codes)).unwrap();
    }

    fn config_path(&self) -> PathBuf {
        self.root.path().join("ghostwriter/config.json")
    }

    fn config(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.config_path()).unwrap()).unwrap()
    }

    fn engines(&self) -> Vec<String> {
        self.engines.0.lock().unwrap().clone()
    }

    fn list(&self) -> Value {
        serde_json::to_value(self.ctx.list_languages().unwrap()).unwrap()
    }

    fn language(&self, code: &str) -> Value {
        self.list()["languages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["code"] == code)
            .cloned()
            .unwrap()
    }
}

// ---- listing and choosing what is installed ----

#[test]
fn the_shipped_catalogue_is_listed_without_any_download() {
    let root = TempDir::new().unwrap();
    let ctx = Ctx::new(root.path().to_path_buf(), vec![root.path().join("models")]);
    assert_eq!(ctx.list_languages().unwrap().languages.len(), 94);
}

#[test]
fn each_language_says_whether_it_is_in_use_ready_or_how_large_it_is() {
    let f = Fixture::with(options(NOWHERE), json!({"enabled": true, "language": "fa"}));
    f.add_by_hand("mine", "sv,xx");
    assert_eq!(f.language("fa")["state"], "in_use");
    assert_eq!(f.language("en")["state"], "ready");
    assert_eq!(f.language("sv")["state"], "ready");
    assert_eq!(f.language("sv")["pack"], "mine");
    let french = f.language("fr");
    assert_eq!(french["state"], "download");
    assert_eq!(french["pack"], "fr-de");
    assert!(french["download_size"].as_u64().unwrap() > 1000);
    let list = f.list();
    assert_eq!(list["model"], "en-fa");
    assert_eq!(list["language"], "fa");
    assert_eq!(list["model_languages"], json!(["en", "fa"]));
    assert_eq!(list["enabled"], true);
    assert_eq!(
        list["packs"],
        json!([
            {"name": "en-fa", "source": "bundled", "languages": ["en", "fa"], "in_use": true},
            {"name": "mine", "source": "added", "languages": ["sv", "xx"], "in_use": false},
        ])
    );
}

#[test]
fn choosing_an_installed_language_takes_effect_at_once_and_changes_two_values() {
    let f = Fixture::new();
    f.add_by_hand("mine", "sv");
    let mut expected = f.config();
    let status = f.ctx.choose_language("sv").unwrap();
    assert_eq!((status.state, status.applied), ("done", true));
    expected["dictation"]["model"] = json!("mine");
    expected["dictation"]["language"] = json!("sv");
    assert_eq!(f.config(), expected);
    assert_eq!(f.engines(), ["mine sv"]);
}

#[test]
fn choosing_while_dictation_is_off_saves_without_switching_it_on() {
    let f = Fixture::with(options(NOWHERE), json!({"enabled": false}));
    f.ctx.choose_language("fa").unwrap();
    assert_eq!(
        f.config()["dictation"],
        json!({"enabled": false, "model": "en-fa", "language": "fa"})
    );
    assert!(f.engines().is_empty());
}

#[test]
fn the_page_can_only_ask_for_a_language_in_the_catalogue() {
    let f = Fixture::new();
    let before = f.config();
    for bad in [
        "xx",
        "../x",
        "http://example.com/a.tzf.gz",
        "/etc/passwd",
        "",
        "FA",
    ] {
        let error = f.ctx.choose_language(bad).unwrap_err();
        assert_eq!(error.code, "validation", "{bad}");
        assert_eq!(error.fields[0].field, "language");
    }
    assert_eq!(f.config(), before);
}

#[test]
fn an_unparsable_config_is_never_overwritten() {
    let f = Fixture::new();
    fs::write(f.config_path(), "{broken").unwrap();
    for code in ["fa", "fr"] {
        let error = f.ctx.choose_language(code).unwrap_err();
        assert_eq!(error.code, "config_unreadable");
    }
    assert_eq!(fs::read_to_string(f.config_path()).unwrap(), "{broken");
}

#[test]
fn a_choice_during_a_recording_says_so_and_changes_nothing() {
    let f = Fixture::new();
    let before = f.config();
    f.busy.store(true, Ordering::SeqCst);
    let error = f.ctx.choose_language("fa").unwrap_err();
    assert_eq!(error.code, "busy");
    assert_eq!(f.config(), before);
    assert!(f.engines().is_empty());
    assert!(f.busy.load(Ordering::SeqCst));
}

// ---- downloading ----

/// How the mock server answers for one pack.
#[derive(Clone)]
enum Reply {
    Body(Vec<u8>),
    Status(u16),
    Redirect(String),
    /// Announces the whole body, sends half and hangs up.
    HangUp(Vec<u8>),
    /// Sends half and then nothing until `Server::release`.
    Pause(Vec<u8>),
    /// Sends everything without saying how much it will be.
    Unsized(Vec<u8>),
}

#[derive(Default)]
struct Served {
    replies: Mutex<HashMap<String, Reply>>,
    requests: Mutex<Vec<String>>,
    released: AtomicBool,
}

struct Server {
    url: String,
    served: Arc<Served>,
}

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let served = Arc::new(Served::default());
        for (name, codes) in [("fr-de", "fr,de"), ("sv", "sv"), ("it", "it")] {
            served
                .replies
                .lock()
                .unwrap()
                .insert(name.into(), Reply::Body(gzip(&content(codes))));
        }
        let state = served.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = state.clone();
                thread::spawn(move || answer(stream, &state));
            }
        });
        Self { url, served }
    }

    fn reply(&self, pack: &str, reply: Reply) {
        self.served
            .replies
            .lock()
            .unwrap()
            .insert(pack.into(), reply);
    }

    fn release(&self) {
        self.served.released.store(true, Ordering::SeqCst);
    }

    fn requests(&self) -> Vec<String> {
        self.served.requests.lock().unwrap().clone()
    }
}

fn answer(mut stream: TcpStream, served: &Served) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut head = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) <= 2 {
            break;
        }
        head.push_str(&line);
    }
    let path = head.split_whitespace().nth(1).unwrap_or_default();
    let pack = path
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches(".tzf.gz")
        .to_string();
    served.requests.lock().unwrap().push(head.clone());
    let reply = served.replies.lock().unwrap().get(&pack).cloned();
    let header = |status: &str, extra: String| {
        format!("HTTP/1.1 {status}\r\nConnection: close\r\n{extra}\r\n")
    };
    let sized = |body: &[u8]| header("200 OK", format!("Content-Length: {}\r\n", body.len()));
    let _ = match reply {
        Some(Reply::Body(body)) => stream
            .write_all(sized(&body).as_bytes())
            .and_then(|()| stream.write_all(&body)),
        Some(Reply::Status(code)) => stream
            .write_all(header(&format!("{code} No"), "Content-Length: 0\r\n".into()).as_bytes()),
        Some(Reply::Redirect(to)) => stream.write_all(
            header(
                "302 Found",
                format!("Location: {to}\r\nContent-Length: 0\r\n"),
            )
            .as_bytes(),
        ),
        Some(Reply::HangUp(body)) => stream
            .write_all(sized(&body).as_bytes())
            .and_then(|()| stream.write_all(&body[..body.len() / 2])),
        Some(Reply::Pause(body)) => {
            let half = body.len() / 2;
            let sent = stream
                .write_all(sized(&body).as_bytes())
                .and_then(|()| stream.write_all(&body[..half]));
            let started = Instant::now();
            while !served.released.load(Ordering::SeqCst)
                && started.elapsed() < Duration::from_secs(20)
            {
                thread::sleep(Duration::from_millis(5));
            }
            sent.and_then(|()| stream.write_all(&body[half..]))
        }
        Some(Reply::Unsized(body)) => stream
            .write_all(header("200 OK", String::new()).as_bytes())
            .and_then(|()| stream.write_all(&body)),
        None => stream.write_all(header("404 Not Found", String::new()).as_bytes()),
    };
}

/// Dictation on, with English and Persian bundled, and a mock server.
fn online() -> (Server, Fixture) {
    let server = Server::new();
    let f = Fixture::with(options(&server.url), json!({"enabled": true}));
    (server, f)
}

fn eventually(condition: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while !condition() && started.elapsed() < Duration::from_secs(20) {
        thread::sleep(Duration::from_millis(5));
    }
    condition()
}

impl Fixture {
    fn status(&self) -> Status {
        self.ctx.download_status().unwrap()
    }

    /// The status once the download has ended.
    fn finished(&self) -> Status {
        assert!(
            eventually(|| ["done", "failed", "cancelled"].contains(&self.status().state)),
            "still {:?}",
            self.status()
        );
        self.status()
    }

    fn model_files(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.models()) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// A download that failed leaves nothing behind and changes nothing.
    fn fails(&self, language: &str, expected: &str) -> String {
        let before = self.config();
        self.ctx.choose_language(language).unwrap();
        let status = self.finished();
        assert_eq!(status.state, "failed", "{status:?}");
        assert!(!status.applied);
        let message = status.message.unwrap();
        assert!(message.contains(expected), "{message}");
        assert_eq!(self.model_files(), Vec::<String>::new(), "{message}");
        assert_eq!(self.config(), before);
        assert!(self.engines().is_empty());
        message
    }
}

const INSTALLED: [&str; 2] = ["fr-de.tzf", "fr-de.tzf.downloaded.json"];

#[test]
fn a_download_is_verified_installed_and_applied() {
    let (server, f) = online();
    let mut expected = f.config();
    let started = f.ctx.choose_language("fr").unwrap();
    assert_eq!(started.state, "downloading");
    assert_eq!(started.pack.as_deref(), Some("fr-de"));
    let status = f.finished();
    assert_eq!((status.state, status.applied), ("done", true), "{status:?}");
    assert_eq!(status.received, status.total);
    assert!(status.total > 1000);
    assert_eq!(f.model_files(), INSTALLED);
    assert_eq!(
        fs::read(f.models().join("fr-de.tzf")).unwrap(),
        content("fr,de")
    );
    expected["dictation"]["model"] = json!("fr-de");
    expected["dictation"]["language"] = json!("fr");
    assert_eq!(f.config(), expected);
    assert_eq!(f.engines(), ["fr-de fr"]);
    assert_eq!(f.language("fr")["state"], "in_use");
    assert_eq!(f.list()["packs"][1]["source"], "downloaded");

    // Now installed: the other language of the pack needs no network.
    f.ctx.choose_language("de").unwrap();
    assert_eq!(server.requests().len(), 1);
    assert_eq!(f.engines(), ["fr-de fr", "fr-de de"]);
    assert_eq!(f.status().state, "idle");
}

#[test]
fn nothing_about_the_user_is_sent() {
    let (server, f) = online();
    f.ctx.choose_language("fr").unwrap();
    f.finished();
    let request = server.requests()[0].to_lowercase();
    for header in ["cookie", "authorization", "referer", "user-agent"] {
        assert!(!request.contains(header), "{request}");
    }
    assert!(!request.contains("raw-test-key"));
}

#[test]
fn an_allowed_redirect_is_followed() {
    let (server, f) = online();
    server.reply("elsewhere", Reply::Body(gzip(&content("fr,de"))));
    server.reply(
        "fr-de",
        Reply::Redirect(format!("{}/cdn/elsewhere", server.url)),
    );
    f.ctx.choose_language("fr").unwrap();
    assert_eq!(f.finished().state, "done");
}

#[test]
fn a_redirect_to_plain_http_is_refused() {
    let (server, f) = online();
    let other = Server::new();
    server.reply(
        "fr-de",
        Reply::Redirect(format!("{}/fr-de.tzf.gz", other.url)),
    );
    f.fails("fr", "HTTPS");
    assert!(other.requests().is_empty());
}

#[test]
fn a_plain_http_address_is_never_requested() {
    let server = Server::new();
    let mut o = options(&server.url);
    o.insecure_origin = None;
    let f = Fixture::with(o, json!({"enabled": true}));
    f.fails("fr", "HTTPS");
    assert!(server.requests().is_empty());
}

#[test]
fn a_file_with_the_wrong_hash_is_thrown_away() {
    let (server, f) = online();
    let mut body = gzip(&content("fr,de"));
    let middle = body.len() / 2;
    body[middle] ^= 1;
    server.reply("fr-de", Reply::Body(body));
    f.fails("fr", "checksum");
}

#[test]
fn unpacked_data_with_the_wrong_hash_or_size_is_thrown_away() {
    let server = Server::new();
    let mut wrong_hash = options(&server.url);
    wrong_hash.catalogue.packs[1].sha256 = "0".repeat(64);
    Fixture::with(wrong_hash, json!({"enabled": true})).fails("fr", "checksum");
    for (size, expected) in [(100, "more data"), (10_000_000, "incomplete")] {
        let mut wrong_size = options(&server.url);
        wrong_size.catalogue.packs[1].size = size;
        Fixture::with(wrong_size, json!({"enabled": true})).fails("fr", expected);
    }
}

#[test]
fn more_data_than_expected_is_refused() {
    let (server, f) = online();
    let mut body = gzip(&content("fr,de"));
    body.extend([0; 100]);
    server.reply("fr-de", Reply::Body(body.clone()));
    f.fails("fr", "more data");
    server.reply("fr-de", Reply::Unsized(body));
    f.fails("fr", "more data");
}

#[test]
fn a_truncated_file_is_refused() {
    let (server, f) = online();
    let body = gzip(&content("fr,de"));
    server.reply("fr-de", Reply::HangUp(body.clone()));
    f.fails("fr", "Network");
    server.reply("fr-de", Reply::Unsized(body[..body.len() - 10].to_vec()));
    f.fails("fr", "incomplete");
}

#[test]
fn a_server_error_is_reported_and_retry_works() {
    let (server, f) = online();
    server.reply("fr-de", Reply::Status(503));
    f.fails("fr", "503");
    server.reply("fr-de", Reply::Body(gzip(&content("fr,de"))));
    f.ctx.choose_language("fr").unwrap();
    assert_eq!(f.finished().state, "done");
}

#[test]
fn a_stalled_download_ends() {
    let server = Server::new();
    let mut o = options(&server.url);
    o.stall = Duration::from_millis(700);
    let f = Fixture::with(o, json!({"enabled": true}));
    server.reply("fr-de", Reply::Pause(gzip(&content("fr,de"))));
    f.fails("fr", "stopped sending");
    server.release();
}

#[test]
fn a_pack_that_does_not_load_or_lacks_the_language_is_not_installed() {
    for (codes, probe_fails) in [("fr,de", true), ("it", false)] {
        let server = Server::new();
        let mut o = options(&server.url);
        if probe_fails {
            o.probe = Arc::new(|_, _| Err("broken".into()));
        } else {
            let body = gzip(&content(codes));
            o.catalogue.packs[1].gz_size = body.len() as u64;
            o.catalogue.packs[1].gz_sha256 = sha(&body);
            o.catalogue.packs[1].size = content(codes).len() as u64;
            o.catalogue.packs[1].sha256 = sha(&content(codes));
            server.reply("fr-de", Reply::Body(body));
        }
        let f = Fixture::with(o, json!({"enabled": true}));
        f.ctx.choose_language("fr").unwrap();
        let status = f.finished();
        assert_eq!(status.state, "failed", "{status:?}");
        assert_eq!(f.model_files(), Vec::<String>::new());
    }
}

/// Cancels, or does `act`, when the download reaches `stage`.
fn at_stage(stage: &'static str, act: impl Fn(&Ctx) + Send + Sync + 'static) -> (Server, Fixture) {
    let server = Server::new();
    let ctx: Arc<OnceLock<Ctx>> = Arc::default();
    let mut o = options(&server.url);
    let seen = ctx.clone();
    o.on_stage = Some(Arc::new(move |now: &str| {
        if now == stage {
            act(seen.get().unwrap());
        }
    }));
    let f = Fixture::with(o, json!({"enabled": true}));
    ctx.set(f.ctx.clone()).unwrap();
    (server, f)
}

#[test]
fn cancel_works_at_every_stage() {
    for stage in ["downloading", "unpacking", "checking", "installing"] {
        let (_server, f) = at_stage(stage, |ctx| drop(ctx.cancel_download().unwrap()));
        let before = f.config();
        f.ctx.choose_language("fr").unwrap();
        assert_eq!(f.finished().state, "cancelled", "{stage}");
        assert_eq!(f.model_files(), Vec::<String>::new(), "{stage}");
        assert_eq!(f.config(), before, "{stage}");
        assert!(f.engines().is_empty(), "{stage}");
    }
}

#[test]
fn cancel_stops_a_transfer_that_is_waiting() {
    let server = Server::new();
    let o = options(&server.url);
    let f = Fixture::with(o, json!({"enabled": true}));
    server.reply("fr-de", Reply::Pause(gzip(&content("fr,de"))));
    f.ctx.choose_language("fr").unwrap();
    assert!(eventually(|| f.status().received > 0));
    let status = f.status();
    assert_eq!(status.state, "downloading");
    assert!(status.received < status.total);
    f.ctx.cancel_download().unwrap();
    assert_eq!(f.finished().state, "cancelled");
    assert_eq!(f.model_files(), Vec::<String>::new());
    server.release();
}

#[test]
fn quitting_cancels_the_download_and_removes_its_file() {
    let server = Server::new();
    let o = options(&server.url);
    let f = Fixture::with(o, json!({"enabled": true}));
    server.reply("fr-de", Reply::Pause(gzip(&content("fr,de"))));
    f.ctx.choose_language("fr").unwrap();
    assert!(eventually(|| f.status().received > 0));
    f.ctx.stop_download();
    assert_eq!(f.status().state, "cancelled");
    assert_eq!(f.model_files(), Vec::<String>::new());
    server.release();
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_is_reported() {
    for suffix in [".gz.part", "-de.part"] {
        let server = Server::new();
        let mut o = options(&server.url);
        o.create = Some(Arc::new(move |path| {
            let full = path.to_string_lossy().ends_with(suffix);
            let target = if full { Path::new("/dev/full") } else { path };
            fs::File::options()
                .write(true)
                .create(true)
                .truncate(false)
                .open(target)
        }));
        let f = Fixture::with(o, json!({"enabled": true}));
        f.fails("fr", "No space");
    }
}

#[cfg(unix)]
#[test]
fn an_unwritable_folder_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let (_server, f) = online();
    fs::create_dir_all(f.models()).unwrap();
    fs::set_permissions(f.models(), fs::Permissions::from_mode(0o500)).unwrap();
    f.fails("fr", "models folder");
    fs::set_permissions(f.models(), fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn only_one_download_runs_at_a_time() {
    let (server, f) = online();
    server.reply("fr-de", Reply::Pause(gzip(&content("fr,de"))));
    f.ctx.choose_language("fr").unwrap();
    let error = f.ctx.choose_language("sv").unwrap_err();
    assert_eq!(error.code, "busy");
    assert_eq!(f.ctx.choose_language("fr").unwrap().state, "downloading");
    // Another language of the pack on its way: that one is wanted now.
    assert_eq!(
        f.ctx.choose_language("de").unwrap().language.as_deref(),
        Some("de")
    );
    server.release();
    assert!(f.finished().applied);
    assert_eq!(f.engines(), ["fr-de de"]);
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn a_choice_made_during_the_download_is_not_overridden() {
    // An installed language chosen in the list, even the one already in use.
    for choice in ["fa", "en"] {
        let server = Server::new();
        let f = Fixture::with(
            options(&server.url),
            json!({"enabled": true, "language": "en"}),
        );
        server.reply("fr-de", Reply::Pause(gzip(&content("fr,de"))));
        f.ctx.choose_language("fr").unwrap();
        assert_eq!(f.ctx.choose_language(choice).unwrap().state, "done");
        assert_eq!(f.status().state, "downloading", "{:?}", f.status());
        server.release();
        let status = f.finished();
        assert_eq!(
            (status.state, status.applied),
            ("done", false),
            "{status:?}"
        );
        assert!(status.message.unwrap().contains("another"));
        assert_eq!(f.config()["dictation"]["language"], choice);
        assert_eq!(f.model_files(), INSTALLED);
        assert_eq!(f.language("fr")["state"], "ready");
    }
}

#[test]
fn a_saved_change_during_the_download_is_not_overridden() {
    let (server, f) = online();
    server.reply("fr-de", Reply::Pause(gzip(&content("fr,de"))));
    f.ctx.choose_language("fr").unwrap();
    f.add_by_hand("other", "en");
    // As Save would leave it.
    let mut config = f.config();
    config["dictation"]["model"] = json!("other");
    fs::write(f.config_path(), config.to_string()).unwrap();
    server.release();
    assert!(!f.finished().applied);
    assert_eq!(f.config()["dictation"]["model"], "other");
}

#[test]
fn a_pack_that_cannot_be_applied_during_a_recording_stays_ready() {
    let (_server, f) = online();
    let before = f.config();
    f.busy.store(true, Ordering::SeqCst);
    f.ctx.choose_language("fr").unwrap();
    let status = f.finished();
    assert_eq!(
        (status.state, status.applied),
        ("done", false),
        "{status:?}"
    );
    assert!(status.message.unwrap().contains("installed"));
    assert_eq!(f.config(), before);
    assert!(f.engines().is_empty());
    assert_eq!(f.language("fr")["state"], "ready");
    assert!(f.busy.load(Ordering::SeqCst));
    // Once the recording ends, choosing it needs no download.
    f.busy.store(false, Ordering::SeqCst);
    assert!(f.ctx.choose_language("fr").unwrap().applied);
    assert_eq!(f.engines(), ["fr-de fr"]);
}

#[test]
fn a_config_broken_during_the_download_is_left_alone() {
    let (server, f) = online();
    server.reply("fr-de", Reply::Pause(gzip(&content("fr,de"))));
    f.ctx.choose_language("fr").unwrap();
    fs::write(f.config_path(), "{broken").unwrap();
    server.release();
    let status = f.finished();
    assert_eq!(
        (status.state, status.applied),
        ("done", false),
        "{status:?}"
    );
    assert_eq!(fs::read_to_string(f.config_path()).unwrap(), "{broken");
    assert_eq!(f.model_files(), INSTALLED);
}

#[test]
fn leftovers_from_a_crash_are_removed_and_never_offered() {
    let (_server, f) = online();
    fs::create_dir_all(f.models()).unwrap();
    for name in [
        ".download-fr-de.gz.part",
        ".download-fr-de.part",
        "sv.tzf.downloaded.json",
    ] {
        fs::write(f.models().join(name), content("sv")).unwrap();
    }
    fs::write(f.models().join("keep.part"), "mine").unwrap();
    assert_eq!(f.language("fr")["state"], "download");
    assert_eq!(f.language("sv")["state"], "download");
    assert_eq!(f.model_files(), ["keep.part"]);
    fs::write(f.models().join(".download-fr-de.part"), "half").unwrap();
    f.ctx.choose_language("fr").unwrap();
    assert!(f.finished().applied);
    assert_eq!(f.model_files(), [INSTALLED[0], INSTALLED[1], "keep.part"]);
}

#[test]
fn a_file_put_there_by_hand_is_never_overwritten() {
    // It has the name of the pack but not the language.
    let (server, f) = online();
    f.add_by_hand("fr-de", "xx");
    let error = f.ctx.choose_language("fr").unwrap_err();
    assert_eq!(error.code, "io");
    assert!(error.message.contains("fr-de.tzf"), "{}", error.message);
    assert!(server.requests().is_empty());
    assert_eq!(
        fs::read(f.models().join("fr-de.tzf")).unwrap(),
        content("xx")
    );

    // It appears while the download runs.
    let (_server, f) = at_stage("installing", |ctx| {
        fs::write(ctx.model_dirs[0].join("fr-de.tzf"), "mine").unwrap();
    });
    f.ctx.choose_language("fr").unwrap();
    assert_eq!(f.finished().state, "failed");
    assert_eq!(f.model_files(), ["fr-de.tzf"]);
    assert_eq!(fs::read(f.models().join("fr-de.tzf")).unwrap(), b"mine");
}

#[cfg(unix)]
#[test]
fn a_link_in_the_models_folder_is_never_written_through() {
    // Planted while the download runs, where its last step writes.
    let (_server, f) = at_stage("installing", |ctx| {
        let models = &ctx.model_dirs[0];
        let victim = models.join("victim");
        fs::write(&victim, "precious").unwrap();
        std::os::unix::fs::symlink(&victim, models.join(INSTALLED[1])).unwrap();
    });
    f.ctx.choose_language("fr").unwrap();
    assert!(f.finished().applied);
    assert_eq!(fs::read(f.models().join("victim")).unwrap(), b"precious");
    assert_eq!(f.list()["packs"][1]["source"], "downloaded");
}

#[test]
fn the_saved_proxy_is_used() {
    let proxy = Server::new();
    let origin = "http://models.invalid";
    let f = Fixture::with(options(origin), json!({"enabled": true}));
    let mut config = f.config();
    config["proxy_url"] = json!(proxy.url.replace("//", "//name:pa55@"));
    fs::write(f.config_path(), config.to_string()).unwrap();
    f.ctx.choose_language("fr").unwrap();
    assert!(f.finished().applied);
    let request = &proxy.requests()[0];
    assert!(
        request.starts_with("GET http://models.invalid/fr-de.tzf.gz "),
        "{request}"
    );
    assert!(
        request
            .to_lowercase()
            .contains("proxy-authorization: basic"),
        "{request}"
    );
}

#[test]
fn an_error_never_shows_the_proxy_credentials() {
    for scheme in ["http", "socks5"] {
        let f = Fixture::with(options("http://models.invalid"), json!({"enabled": true}));
        let mut config = f.config();
        config["proxy_url"] = json!(format!("{scheme}://name:pa55@127.0.0.1:1"));
        fs::write(f.config_path(), config.to_string()).unwrap();
        f.ctx.choose_language("fr").unwrap();
        let status = f.finished();
        assert_eq!(status.state, "failed");
        let shown = serde_json::to_string(&status).unwrap();
        assert!(
            !shown.contains("pa55") && !shown.contains("name:"),
            "{shown}"
        );
    }
}

// ---- removing ----

#[test]
fn only_a_downloaded_pack_that_is_not_in_use_can_be_removed() {
    let (_server, f) = online();
    f.add_by_hand("mine", "sv");
    f.ctx.choose_language("fr").unwrap();
    f.finished();
    for pack in ["fr-de", "en-fa", "mine", "it", "../bundled/en-fa", ""] {
        let error = f.ctx.remove_language_pack(pack).unwrap_err();
        assert_eq!(error.code, "validation", "{pack}");
        assert_eq!(error.fields[0].field, "pack");
    }
    f.ctx.choose_language("fa").unwrap();
    let list = serde_json::to_value(f.ctx.remove_language_pack("fr-de").unwrap()).unwrap();
    assert_eq!(list["packs"].as_array().unwrap().len(), 2);
    assert_eq!(f.model_files(), ["mine.tzf"]);
    assert_eq!(f.language("fr")["state"], "download");
}

#[test]
fn a_downloaded_pack_replaced_by_hand_counts_as_added() {
    let (_server, f) = online();
    f.ctx.choose_language("fr").unwrap();
    f.finished();
    f.ctx.choose_language("fa").unwrap();
    fs::write(f.models().join("fr-de.tzf"), "PACK:fr mine now").unwrap();
    let error = f.ctx.remove_language_pack("fr-de").unwrap_err();
    assert_eq!(error.code, "validation");
    assert_eq!(f.list()["packs"][1]["source"], "added");
}

#[test]
fn going_back_to_the_downloading_language_applies_it() {
    let (server, f) = online();
    server.reply("fr-de", Reply::Pause(gzip(&content("fr,de"))));
    f.ctx.choose_language("fr").unwrap();
    f.ctx.choose_language("fa").unwrap();
    f.ctx.choose_language("fr").unwrap();
    server.release();
    let status = f.finished();
    assert!(status.applied, "{status:?}");
    assert_eq!(f.config()["dictation"]["language"], "fr");
}

#[test]
fn a_download_still_stopping_is_not_taken_for_a_new_one() {
    let answer: Arc<Mutex<Option<&'static str>>> = Arc::default();
    let seen = answer.clone();
    let (_server, f) = at_stage("unpacking", move |ctx| {
        ctx.cancel_download().unwrap();
        *seen.lock().unwrap() = ctx.choose_language("fr").err().map(|e| e.code);
    });
    f.ctx.choose_language("fr").unwrap();
    assert_eq!(f.finished().state, "cancelled");
    assert_eq!(*answer.lock().unwrap(), Some("busy"));
}

#[test]
fn the_pack_in_use_wins_over_the_preferred_one() {
    let f = Fixture::with(options(NOWHERE), json!({"enabled": true, "model": "mine"}));
    f.add_by_hand("mine", "en,fa");
    assert_eq!(f.language("fa")["pack"], "mine");
    f.ctx.choose_language("fa").unwrap();
    assert_eq!(f.config()["dictation"]["model"], "mine");
}

#[test]
fn a_refused_choice_does_not_count_as_one() {
    let (server, f) = online();
    server.reply("fr-de", Reply::Pause(gzip(&content("fr,de"))));
    f.ctx.choose_language("fr").unwrap();
    f.busy.store(true, Ordering::SeqCst);
    assert_eq!(f.ctx.choose_language("fa").unwrap_err().code, "busy");
    f.busy.store(false, Ordering::SeqCst);
    server.release();
    assert!(f.finished().applied);
}

#[test]
fn a_saved_proxy_that_cannot_be_used_never_means_a_direct_connection() {
    let (server, f) = online();
    let mut config = f.config();
    config["proxy_url"] = json!("ftp://name:pa55@127.0.0.1:1");
    fs::write(f.config_path(), config.to_string()).unwrap();
    f.ctx.choose_language("fr").unwrap();
    let status = f.finished();
    assert_eq!(status.state, "failed", "{status:?}");
    assert!(status.message.unwrap().contains("proxy"));
    assert!(server.requests().is_empty());
}

#[test]
fn choosing_after_dictation_was_switched_off_in_the_file_unloads_the_engine() {
    let f = Fixture::new();
    let mut config = f.config();
    config["dictation"]["enabled"] = json!(false);
    fs::write(f.config_path(), config.to_string()).unwrap();
    f.ctx.choose_language("fa").unwrap();
    assert_eq!(f.engines(), ["stop"]);
}

#[test]
fn saving_the_downloading_language_meanwhile_still_counts_as_applied() {
    let (server, f) = online();
    server.reply("fr-de", Reply::Pause(gzip(&content("fr,de"))));
    f.ctx.choose_language("fr").unwrap();
    let mut config = f.config();
    config["dictation"]["model"] = json!("fr-de");
    config["dictation"]["language"] = json!("fr");
    fs::write(f.config_path(), config.to_string()).unwrap();
    server.release();
    let status = f.finished();
    assert!(status.applied, "{status:?}");
    assert_eq!(f.engines(), ["fr-de fr"]);
}

// ---- choosing Automatic or a particular pack ----

fn choose(f: &Fixture, language: &str, pack: Option<&str>) -> Result<Status, String> {
    f.ctx.choose(language, pack).map_err(|e| {
        let field = e.fields.first().map_or("", |f| f.field.as_str());
        format!("{} {field}", e.code)
    })
}

#[test]
fn automatic_is_offered_only_with_the_detector_and_uses_the_current_pack() {
    let f = Fixture::with(options(NOWHERE), json!({"enabled": true, "language": "fa"}));
    assert_eq!(f.list()["auto"], false);
    assert_eq!(choose(&f, "auto", None).unwrap_err(), "validation language");
    fs::write(f.root.path().join("bundled/tinylid.bin"), "x").unwrap();
    assert_eq!(f.list()["auto"], true);
    let status = choose(&f, "auto", None).unwrap();
    assert_eq!((status.state, status.applied), ("done", true));
    assert_eq!(f.config()["dictation"]["model"], "en-fa");
    assert_eq!(f.config()["dictation"]["language"], "auto");
    assert_eq!(f.engines(), ["en-fa auto"]);
}

#[test]
fn a_hand_added_pack_can_be_chosen_over_the_preferred_one() {
    let f = Fixture::new();
    f.add_by_hand("mine", "en,xx");
    for code in ["en", "xx"] {
        assert!(choose(&f, code, Some("mine")).unwrap().applied, "{code}");
        assert_eq!(f.config()["dictation"]["model"], "mine");
        assert_eq!(f.config()["dictation"]["language"], code);
    }
    let before = f.config();
    assert_eq!(
        choose(&f, "fr", Some("mine")).unwrap_err(),
        "validation language"
    );
    assert_eq!(
        choose(&f, "en", Some("../x")).unwrap_err(),
        "validation pack"
    );
    assert_eq!(f.config(), before);
}

#[test]
fn a_save_that_keeps_the_language_does_not_undo_a_choice() {
    // Off, so that Save does not load the made-up pack.
    let f = Fixture::with(options(NOWHERE), json!({"enabled": false}));
    let mut view = serde_json::to_value(f.ctx.view()).unwrap();
    f.ctx.choose_language("fa").unwrap();
    view["keep_language"] = json!(true);
    view["proxy_url"] = json!("http://127.0.0.1:9");
    let saved = f.ctx.save(serde_json::from_value(view).unwrap()).unwrap();
    assert_eq!(saved.dictation.language, "fa");
    assert_eq!(f.config()["dictation"]["language"], "fa");
    assert_eq!(f.config()["proxy_url"], "http://127.0.0.1:9");
}
