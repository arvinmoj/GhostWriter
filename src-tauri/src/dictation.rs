//! Offline speech to text. Nothing here uses the network or logs what was said.

use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Instant;
use thiserror::Error;
use tinyasr::{Models, Transcription, Word};

/// Shorter recordings (0.5 s at 16 kHz) are accidental taps, which the
/// recognizer can still turn into text.
const MIN_SAMPLES: usize = 8_000;

#[derive(Debug, Clone, Error)]
pub enum DictationError {
    #[error("Unsupported dictation language {language:?}. Valid values: {valid}")]
    UnsupportedLanguage { language: String, valid: String },
    #[error("Could not load the dictation model: {0}")]
    Load(String),
    #[error("Dictation failed: {0}")]
    Recognition(String),
    #[error("The dictation engine stopped; restart GhostWriter")]
    Stopped,
    #[error("Invalid dictation model name {0:?}: use a pack name such as \"en-fa\"")]
    InvalidModelName(String),
    #[error("Dictation model file {name} not found in: {searched}")]
    ModelFileNotFound { name: String, searched: String },
}

/// File name of a recognizer pack. Only plain names are accepted, so the
/// configured value cannot point outside the models directories.
fn pack_file(model: &str) -> Result<String, DictationError> {
    if model.is_empty() || model.contains(['/', '\\', ':']) || model.contains("..") {
        return Err(DictationError::InvalidModelName(model.to_string()));
    }
    Ok(format!("{model}.tzf"))
}

/// The first `name` found, in the order of `dirs`.
fn find_file(name: &str, dirs: &[PathBuf]) -> Result<PathBuf, DictationError> {
    dirs.iter()
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| DictationError::ModelFileNotFound {
            name: name.to_string(),
            searched: dirs
                .iter()
                .map(|d| d.display().to_string())
                .collect::<Vec<_>>()
                .join(", "),
        })
}

/// Where model files are looked up: the user's directory first, so other packs
/// can be dropped in, then the models bundled with the app.
pub fn model_dirs(bundled: Option<PathBuf>) -> Vec<PathBuf> {
    let mut dirs = vec![crate::config::config_dir().join("models")];
    dirs.extend(bundled);
    dirs
}

/// `None` means auto detection; otherwise the pack's own code for `language`.
pub(crate) fn resolve_language(
    language: &str,
    langs: &[&str],
) -> Result<Option<String>, DictationError> {
    let wanted = language.trim().to_lowercase().replace('_', "-");
    if wanted == "auto" {
        return Ok(None);
    }
    let normal = |code: &str| code.to_lowercase().replace('_', "-");
    langs
        .iter()
        .find(|code| normal(code) == wanted)
        .or_else(|| {
            langs
                .iter()
                .find(|code| normal(code).split('-').next() == Some(wanted.as_str()))
        })
        .map(|code| Some(code.to_string()))
        .ok_or_else(|| DictationError::UnsupportedLanguage {
            language: language.to_string(),
            valid: format!("auto, {}", langs.join(", ")),
        })
}

fn join_words(words: impl IntoIterator<Item = Word>) -> String {
    let mut text = String::new();
    for word in words {
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    text.trim().to_string()
}

enum Language {
    Auto(Box<tinyasr::lid::Model>),
    Fixed(String),
}

struct Loaded {
    models: Models,
    language: Language,
}

impl Loaded {
    fn load(model: &str, language: &str, dirs: &[PathBuf]) -> Result<Self, DictationError> {
        let load_error = |e: &str| DictationError::Load(e.to_string());
        let asr = find_file(&pack_file(model)?, dirs)?;
        let vad = find_file("silero_vad.onnx", dirs)?;
        let threads = thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(4);

        let mut models = Models::load_file(asr, &vad).map_err(load_error)?;
        models.set_threads(threads);

        let language = match resolve_language(language, &models.langs())? {
            Some(code) => Language::Fixed(code),
            None => {
                let path = find_file("tinylid.bin", dirs)?;
                let mut lid = tinyasr::lid::Model::from_file(path).map_err(load_error)?;
                let vad = std::fs::read(vad).map_err(|e| load_error(&e.to_string()))?;
                // Without the VAD, tinylid does not reject silence.
                lid.set_vad(&vad).map_err(load_error)?;
                lid.set_threads(threads);
                Language::Auto(Box::new(lid))
            }
        };
        Ok(Self { models, language })
    }

    fn recognize(&self, samples: &[f32]) -> Result<String, DictationError> {
        if samples.len() < MIN_SAMPLES {
            return Ok(String::new());
        }
        let code = match &self.language {
            Language::Fixed(code) => code.clone(),
            Language::Auto(lid) => match lid.detect(samples, &self.models.langs()) {
                Some((code, _)) => code,
                None => return Ok(String::new()),
            },
        };
        let mut transcription = Transcription::new(&self.models, &code, tinyasr::DEFAULT_BEAM)
            .map_err(DictationError::Recognition)?;
        transcription.push(samples);
        transcription.finish();
        Ok(join_words(transcription.flatten()))
    }
}

/// Keeps the worker thread, and so dictation, alive if the recognizer panics.
fn catch_panic(
    recognize: impl FnOnce() -> Result<String, DictationError>,
) -> Result<String, DictationError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(recognize))
        .unwrap_or_else(|_| Err(DictationError::Recognition("internal error".into())))
}

/// The languages of a pack, read from the pack itself, and whether automatic
/// detection is available. Loads the pack, so do not call it on the UI thread.
pub fn pack_languages(
    model: &str,
    dirs: &[PathBuf],
) -> Result<(Vec<String>, bool), DictationError> {
    let asr = find_file(&pack_file(model)?, dirs)?;
    let languages = file_languages(&asr, dirs)?;
    Ok((languages, find_file("tinylid.bin", dirs).is_ok()))
}

/// The languages of the pack at `asr`, found by loading it.
pub(crate) fn file_languages(
    asr: &std::path::Path,
    dirs: &[PathBuf],
) -> Result<Vec<String>, DictationError> {
    let file = asr
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let vad = find_file("silero_vad.onnx", dirs)?;
    let broken = |reason: &str| DictationError::Load(format!("{file}: {reason}"));
    // A damaged pack must be an error, not the end of the caller.
    let loaded = std::panic::catch_unwind(|| {
        Models::load_file(asr, vad).map(|m| {
            m.langs()
                .iter()
                .map(|code| code.to_string())
                .collect::<Vec<_>>()
        })
    });
    loaded
        .map_err(|_| broken("the file is damaged"))?
        .map_err(broken)
}

type Reply = mpsc::Sender<Result<String, DictationError>>;

/// The loaded models, owned by a worker thread for the life of the engine.
pub struct Engine {
    requests: mpsc::Sender<(Vec<f32>, Reply)>,
}

impl Engine {
    /// Returns at once; the models load on the worker thread. A load error is
    /// logged and returned by every `transcribe` call.
    pub fn start(model: &str, language: &str, dirs: Vec<PathBuf>) -> Self {
        let (requests, queue) = mpsc::channel::<(Vec<f32>, Reply)>();
        let (model, language) = (model.to_string(), language.to_string());
        thread::spawn(move || {
            let started = Instant::now();
            let loaded = Loaded::load(&model, &language, &dirs);
            match &loaded {
                Ok(_) => log::info!("Dictation models loaded in {:?}", started.elapsed()),
                Err(e) => log::error!("{}", e),
            }
            for (samples, reply) in queue {
                let started = Instant::now();
                let result = match &loaded {
                    Ok(loaded) => catch_panic(|| loaded.recognize(&samples)),
                    Err(e) => Err(e.clone()),
                };
                if let Ok(text) = &result {
                    log::info!(
                        "Transcribed {:.1} s of audio into {} characters in {:?}",
                        samples.len() as f32 / tinyasr::SAMPLE_RATE as f32,
                        text.chars().count(),
                        started.elapsed()
                    );
                }
                // The caller may have gone away; nothing to do then.
                let _ = reply.send(result);
            }
            drop(loaded);
            log::info!("Dictation models unloaded");
        });
        Self { requests }
    }

    /// Text for 16 kHz mono samples in [-1, 1]; empty for silence. Blocks until
    /// done, so do not call it on the UI thread.
    pub fn transcribe(&self, samples: &[f32]) -> Result<String, DictationError> {
        let (reply, result) = mpsc::channel();
        self.requests
            .send((samples.to_vec(), reply))
            .map_err(|_| DictationError::Stopped)?;
        result.recv().map_err(|_| DictationError::Stopped)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn touch(dir: &std::path::Path, name: &str) {
        fs::write(dir.join(name), b"x").unwrap();
    }

    #[test]
    fn user_models_win_and_missing_ones_come_from_the_bundle() {
        let user = tempfile::tempdir().unwrap();
        let bundled = tempfile::tempdir().unwrap();
        touch(user.path(), "en-fa.tzf");
        touch(bundled.path(), "en-fa.tzf");
        touch(bundled.path(), "silero_vad.onnx");
        let dirs = [user.path().to_path_buf(), bundled.path().to_path_buf()];

        assert_eq!(
            find_file("en-fa.tzf", &dirs).unwrap(),
            user.path().join("en-fa.tzf")
        );
        assert_eq!(
            find_file("silero_vad.onnx", &dirs).unwrap(),
            bundled.path().join("silero_vad.onnx")
        );
    }

    #[test]
    fn a_missing_file_names_itself_and_the_searched_directories() {
        let dir = tempfile::tempdir().unwrap();
        let err = find_file("fa.tzf", &[dir.path().to_path_buf()])
            .unwrap_err()
            .to_string();
        assert!(err.contains("fa.tzf"), "{err}");
        assert!(err.contains(&dir.path().display().to_string()), "{err}");
    }

    fn word(text: &str, join: bool) -> Word {
        Word {
            text: text.to_string(),
            start: 0.0,
            end: 0.0,
            join,
        }
    }

    #[test]
    fn words_are_joined_with_spaces_except_where_join_says_not_to() {
        let words = [
            word("سلام", false),
            word("Wi", false),
            word("-Fi", true),
            word("ok.\n", false),
        ];
        assert_eq!(join_words(words), "سلام Wi-Fi ok.");
        assert_eq!(join_words([]), "");
    }

    #[test]
    fn auto_and_the_packs_languages_are_accepted() {
        let langs = ["en", "fa"];
        assert_eq!(resolve_language("auto", &langs).unwrap(), None);
        assert_eq!(resolve_language(" AUTO ", &langs).unwrap(), None);
        assert_eq!(resolve_language("FA", &langs).unwrap(), Some("fa".into()));
        assert_eq!(
            resolve_language("uz", &["uz-Latn"]).unwrap(),
            Some("uz-Latn".into())
        );
    }

    #[test]
    fn an_unsupported_language_names_the_valid_ones() {
        for bad in ["de", "", "en,fa"] {
            let err = resolve_language(bad, &["en", "fa"])
                .unwrap_err()
                .to_string();
            assert!(err.contains("auto, en, fa"), "{err}");
        }
    }

    #[test]
    fn user_models_are_searched_before_bundled_ones() {
        let dirs = model_dirs(Some(PathBuf::from("bundle")));
        assert_eq!(
            dirs,
            [
                crate::config::config_dir().join("models"),
                PathBuf::from("bundle")
            ]
        );
        assert_eq!(model_dirs(None).len(), 1);
    }

    #[test]
    fn loading_without_model_files_fails_with_the_file_name() {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::start("en-fa", "auto", vec![dir.path().to_path_buf()]);
        for _ in 0..2 {
            let err = engine.transcribe(&[0.0; 16_000]).unwrap_err().to_string();
            assert!(err.contains("en-fa.tzf"), "{err}");
        }
    }

    #[test]
    fn a_panic_while_recognizing_is_an_error_and_not_the_end_of_the_engine() {
        let result = catch_panic(|| panic!("expected by this test"));
        assert!(matches!(result, Err(DictationError::Recognition(_))));
        assert_eq!(catch_panic(|| Ok("text".into())).unwrap(), "text");
    }

    #[test]
    fn model_names_cannot_leave_the_models_directory() {
        for bad in ["", "..", "../x", "a/b", "a\\b", "/etc/x", "C:x", "x..y"] {
            assert!(
                matches!(pack_file(bad), Err(DictationError::InvalidModelName(_))),
                "{bad:?} was accepted"
            );
        }
        assert_eq!(pack_file("en-fa").unwrap(), "en-fa.tzf");
        assert_eq!(pack_file("ta-te-kn-ml").unwrap(), "ta-te-kn-ml.tzf");
    }
}
