//! Loads one recognizer pack in the pinned engine and prints what it found as
//! JSON, for scripts/make-catalogue.mjs and docs/dictation-languages.md. Run it
//! once per pack, so that the peak memory is that pack's own.
//!
//!   probe_pack <pack.tzf> <silero_vad.onnx> [<code>=<16 kHz mono 16-bit wav>]...
//!
//! An empty code means the pack's first language.

use std::time::Instant;
use tinyasr::{Models, Transcription};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [pack, vad, clips @ ..] = args.as_slice() else {
        return Err("usage: probe_pack <pack.tzf> <silero_vad.onnx> [<code>=<wav>]...".into());
    };

    let started = Instant::now();
    let mut models = Models::load_file(pack, vad)?;
    models.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
    let load_ms = started.elapsed().as_millis() as u64;
    let langs = models.langs();

    let mut texts = Vec::new();
    for clip in clips {
        let (code, path) = clip.split_once('=').ok_or("a clip is <code>=<wav>")?;
        let code = if code.is_empty() {
            langs.first().ok_or("the pack names no language")?
        } else {
            code
        };
        let mut transcription = Transcription::new(&models, code, tinyasr::DEFAULT_BEAM)?;
        transcription.push(&samples(path)?);
        transcription.finish();
        let mut text = String::new();
        for word in transcription.flatten() {
            if !text.is_empty() && !word.join {
                text.push(' ');
            }
            text.push_str(&word.text);
        }
        texts.push(text.trim().to_string());
    }

    let report = serde_json::json!({
        "langs": langs,
        "load_ms": load_ms,
        "peak_kb": peak_kb(),
        "texts": texts,
    });
    println!("{report}");
    Ok(())
}

fn samples(path: &str) -> Result<Vec<f32>, String> {
    let wav = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let data = wav
        .windows(4)
        .position(|w| w == b"data")
        .ok_or_else(|| format!("{path}: not a wav file"))?;
    Ok(wav[data + 8..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
        .collect())
}

/// The most memory this process has held, where the system says (Linux).
fn peak_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|l| l.strip_prefix("VmHWM:"))?;
    line.split_whitespace().next()?.parse().ok()
}
