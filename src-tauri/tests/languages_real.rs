//! One real download from Hugging Face, then recognition of a clip in that
//! language. Ignored: it needs the network and the bundled models. Run it
//! with a temporary HOME:
//!
//!   HOME=$(mktemp -d) CLIP=<16 kHz mono 16-bit wav> \
//!     cargo test --release --test languages_real -- --ignored --nocapture
//!
//! `LANGUAGE_CODE` is the clip's language, "es" if not set.
#![cfg(feature = "dictation")]

use ghostwriter_lib::config::config_dir;
use ghostwriter_lib::dictation::Engine;
use ghostwriter_lib::settings::Ctx;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[test]
#[ignore = "downloads from Hugging Face"]
fn a_downloaded_language_recognizes_speech() {
    let home = PathBuf::from(std::env::var_os("HOME").expect("HOME"));
    assert!(
        home.starts_with(std::env::temp_dir()),
        "set HOME to a temporary folder"
    );
    let clip = std::fs::read(std::env::var("CLIP").expect("CLIP")).unwrap();
    let language = std::env::var("LANGUAGE_CODE").unwrap_or_else(|_| "es".into());

    let dirs = vec![
        config_dir().join("models"),
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/models")),
    ];
    let ctx = Ctx::new(config_dir(), dirs.clone());
    let started = Instant::now();
    let first = ctx.choose_language(&language).unwrap();
    assert_eq!(first.state, "downloading", "already installed: {first:?}");
    let status = loop {
        let status = ctx.download_status().unwrap();
        if ["done", "failed", "cancelled"].contains(&status.state) {
            break status;
        }
        assert!(started.elapsed() < Duration::from_secs(900), "{status:?}");
        std::thread::sleep(Duration::from_millis(200));
    };
    println!("{status:?} after {:?}", started.elapsed());
    assert!(status.applied, "{status:?}");

    let dictation = ctx.view().dictation;
    assert_eq!(dictation.language, language);
    let data = clip.windows(4).position(|w| w == b"data").expect("a wav");
    let samples: Vec<f32> = clip[data + 8..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
        .collect();
    let text = Engine::start(&dictation.model, &dictation.language, dirs)
        .transcribe(&samples)
        .unwrap();
    println!("pack {}, {language}: {text}", dictation.model);
    assert!(text.split_whitespace().count() > 3, "{text}");
}
