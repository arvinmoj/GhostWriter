//! Real capture through cpal. Run only with `scripts/test-audio-e2e.sh`, which
//! provides a private PipeWire server without any real microphone.
#![cfg(all(target_os = "linux", feature = "dictation"))]

use ghostwriter_lib::audio::{self, AudioError};
use ghostwriter_lib::dictation::Engine;
use std::path::PathBuf;
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

/// Panics unless this process talks to the script's private server, so that
/// running ignored tests by hand never records a real microphone.
fn private_server_only() {
    let private = std::env::var("GHOSTWRITER_AUDIO_E2E").ok();
    assert!(
        private.is_some() && private == std::env::var("XDG_RUNTIME_DIR").ok(),
        "run scripts/test-audio-e2e.sh"
    );
    let _ = env_logger::try_init();
}

fn manifest(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn pactl(args: &[&str]) -> String {
    let out = Command::new("pactl").args(args).output().unwrap();
    assert!(out.status.success(), "pactl {args:?} failed");
    String::from_utf8(out.stdout).unwrap()
}

/// How many streams this process is recording with.
fn recording_streams() -> usize {
    sleep(Duration::from_millis(300));
    let ours = format!("application.process.id = \"{}\"", std::process::id());
    pactl(&["list", "source-outputs"]).matches(&ours).count()
}

#[test]
#[ignore = "needs scripts/test-audio-e2e.sh"]
fn without_a_microphone() {
    private_server_only();
    for _ in 0..2 {
        assert_eq!(audio::start().err(), Some(AudioError::NotFound));
    }
}

#[test]
#[ignore = "needs scripts/test-audio-e2e.sh"]
fn speech_played_into_the_null_sink_is_transcribed() {
    private_server_only();
    let engine = Engine::start("en-fa", "auto", vec![manifest("models")]);
    // Load the models first, so that transcription cannot hide a slow start.
    engine.transcribe(&[0.0; 16_000]).unwrap();

    assert_eq!(recording_streams(), 0);
    let recording = audio::start().unwrap();
    assert_eq!(recording_streams(), 1);
    let played = Command::new("paplay")
        .arg("--device=ghost_null")
        .arg(manifest("tests/fixtures/en.wav"))
        .status()
        .unwrap();
    assert!(played.success());
    sleep(Duration::from_millis(100));
    let samples = recording.stop().unwrap();
    assert_eq!(recording_streams(), 0, "microphone still open after stop");

    let peak = samples.iter().fold(0.0f32, |p, s| p.max(s.abs()));
    println!("{} samples, peak {peak:.3}", samples.len());
    let text = engine.transcribe(&samples).unwrap();
    println!("transcript of the test fixture: {text}");
    assert!(text.to_lowercase().contains("door"), "{text}");
}

#[test]
#[ignore = "needs scripts/test-audio-e2e.sh"]
fn releasing_at_once_keeps_the_latest_audio() {
    private_server_only();
    for _ in 0..3 {
        let started = std::time::Instant::now();
        let recording = audio::start().unwrap();
        println!("start took {:?}", started.elapsed());
        assert!(started.elapsed() < Duration::from_millis(500), "slow start");
        sleep(Duration::from_secs(1));
        let samples = recording.stop().unwrap();
        println!("{} samples after about 1 s", samples.len());
        assert!(samples.len() > 12_000, "lost audio: {}", samples.len());
        assert_eq!(recording_streams(), 0);
    }
    drop(audio::start().unwrap());
    assert_eq!(recording_streams(), 0, "microphone still open after drop");
}

#[test]
#[ignore = "needs scripts/test-audio-e2e.sh"]
fn repeated_recordings_do_not_accumulate_threads_or_files() {
    private_server_only();
    let count = |dir: &str| std::fs::read_dir(dir).unwrap().count();
    let usage = || {
        sleep(Duration::from_millis(500));
        (count("/proc/self/task"), count("/proc/self/fd"))
    };
    let record = || {
        let recording = audio::start().unwrap();
        sleep(Duration::from_millis(100));
        recording.stop().unwrap();
    };
    record();
    let before = usage();
    for _ in 0..10 {
        record();
    }
    let after = usage();
    println!("(threads, open files): {before:?} then {after:?}");
    assert!(after.0 <= before.0 + 1 && after.1 <= before.1 + 2);
}

#[test]
#[ignore = "needs scripts/test-audio-e2e.sh"]
fn unplugging_during_a_recording() {
    private_server_only();
    let recording = audio::start().unwrap();
    sleep(Duration::from_secs(1));
    pactl(&["unload-module", "module-remap-source"]);
    sleep(Duration::from_secs(3));
    let result = recording.stop().map(|s| s.len());
    println!("stop: {result:?}");
    assert_eq!(result, Err(AudioError::Disconnected));
}
