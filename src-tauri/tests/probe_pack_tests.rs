//! examples/probe_pack, which scripts/make-catalogue.mjs runs once per pack.
//! `cargo test` builds the example; before running only this file, run
//! `cargo build --example probe_pack`.
#![cfg(feature = "dictation")]

use std::path::PathBuf;
use std::process::{Command, Output};

fn probe(args: &[&std::path::Path]) -> Output {
    // The examples are in the profile directory, above the test binary. How far
    // above depends on the cargo version.
    let example = format!("examples/probe_pack{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe()
        .unwrap()
        .ancestors()
        .map(|dir| dir.join(&example))
        .find(|path| path.is_file())
        .expect("probe_pack is not built: cargo build --example probe_pack");
    Command::new(exe).args(args).output().unwrap()
}

fn manifest(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

#[test]
fn a_damaged_pack_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("bad.tzf");
    std::fs::write(&pack, b"not a pack").unwrap();
    let out = probe(&[&pack, &pack]);
    assert!(!out.status.success());
    assert!(!out.stderr.is_empty());
}

#[test]
fn reports_languages_load_time_memory_and_the_text_of_each_clip() {
    let pack = manifest("models/en-fa.tzf");
    let vad = manifest("models/silero_vad.onnx");
    if !pack.is_file() || !vad.is_file() {
        eprintln!("SKIPPED: run `npm run fetch-models`");
        return;
    }
    let en = format!("en={}", manifest("tests/fixtures/en.wav").display());
    let out = probe(&[&pack, &vad, en.as_ref()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["langs"], serde_json::json!(["en", "fa"]));
    assert!(report["load_ms"].as_u64().unwrap() > 0);
    if cfg!(target_os = "linux") {
        assert!(report["peak_kb"].as_u64().unwrap() > 10_000);
    }
    let text = report["texts"][0].as_str().unwrap().to_lowercase();
    assert!(text.contains("door"), "{text}");
}
