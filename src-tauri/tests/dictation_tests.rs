//! Real recognition with the model files from `npm run fetch-models`.
#![cfg(feature = "dictation")]

use ghostwriter_lib::dictation::{DictationError, Engine};
use std::io::Write;
use std::path::PathBuf;

/// The models directory, or None (with a message) if the models are absent.
fn models() -> Option<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("models");
    for name in ["en-fa.tzf", "silero_vad.onnx", "tinylid.bin"] {
        if !dir.join(name).is_file() {
            // Written directly so the test harness cannot hide it.
            let _ = writeln!(
                std::io::stderr(),
                "SKIPPED: {name} is not in {}; run `npm run fetch-models`",
                dir.display()
            );
            return None;
        }
    }
    Some(dir)
}

/// 16 kHz mono speech from tests/fixtures (see its README).
fn clip(name: &str) -> Vec<f32> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let wav = std::fs::read(path).unwrap();
    let data = wav.windows(4).position(|w| w == b"data").unwrap() + 8;
    wav[data..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
        .collect()
}

fn run(dir: &std::path::Path, language: &str, samples: &[f32]) -> String {
    Engine::start("en-fa", language, vec![dir.to_path_buf()])
        .transcribe(samples)
        .unwrap()
}

#[test]
fn english_and_persian_with_auto_and_explicit_language() {
    let Some(dir) = models() else { return };
    let engine = Engine::start("en-fa", "auto", vec![dir.clone()]);

    // The same loaded engine serves both languages, one after the other.
    let en = engine.transcribe(&clip("en.wav")).unwrap();
    let fa = engine.transcribe(&clip("fa.wav")).unwrap();
    assert!(en.to_lowercase().contains("door"), "{en}");
    assert!(fa.contains("مردم"), "{fa}");
    for text in [&en, &fa] {
        assert_eq!(text, text.trim());
    }

    assert_eq!(run(&dir, "en", &clip("en.wav")), en);
    assert_eq!(run(&dir, "fa", &clip("fa.wav")), fa);
}

#[test]
fn silence_and_very_short_audio_give_empty_text() {
    let Some(dir) = models() else { return };
    for language in ["auto", "en", "fa"] {
        assert_eq!(run(&dir, language, &vec![0.0; 3 * 16_000]), "");
        assert_eq!(run(&dir, language, &[]), "");
        assert_eq!(run(&dir, language, &clip("fa.wav")[20_000..27_999]), "");
    }
}

#[test]
fn a_language_the_pack_lacks_is_an_error_naming_the_valid_ones() {
    let Some(dir) = models() else { return };
    let err = Engine::start("en-fa", "de", vec![dir])
        .transcribe(&[0.0; 16_000])
        .unwrap_err();
    assert!(matches!(err, DictationError::UnsupportedLanguage { .. }));
    assert!(err.to_string().contains("auto, en, fa"), "{err}");
}
