use std::fs;
use std::path::{Path, PathBuf};

/// Recreated at every start, so the panel does not rename or delete it.
pub const DEFAULT_FILE: &str = "default.md";
/// Present once the samples have been created, so deleted ones stay deleted.
const SAMPLES_MARKER: &str = ".samples-created";

pub fn load_instruction(path: &Path) -> Result<String, InstructionError> {
    if !path.exists() {
        return Err(InstructionError::FileNotFound(path.display().to_string()));
    }

    let content = fs::read_to_string(path)?;

    if content.trim().is_empty() {
        return Err(InstructionError::EmptyFile(path.display().to_string()));
    }

    Ok(content)
}

pub fn default_instruction() -> String {
    r#"You are a helpful AI assistant. Improve the user's text for clarity,
grammar, and style while preserving the original meaning and tone. Focus on
making the text more professional and polished without adding unnecessary
information."#
        .to_string()
}

pub fn ensure_default_instruction(
    config_dir: &std::path::Path,
) -> Result<std::path::PathBuf, InstructionError> {
    let instructions_dir = config_dir.join("instructions");
    fs::create_dir_all(&instructions_dir)?;

    let default_path = instructions_dir.join("default.md");
    if !default_path.exists() {
        fs::write(&default_path, default_instruction())?;
    }

    Ok(default_path)
}

pub fn create_sample_instructions(config_dir: &std::path::Path) -> Result<(), InstructionError> {
    let instructions_dir = config_dir.join("instructions");
    fs::create_dir_all(&instructions_dir)?;

    let marker = instructions_dir.join(SAMPLES_MARKER);
    if marker.exists() {
        return Ok(());
    }

    let grammar_path = instructions_dir.join("grammar.md");
    if !grammar_path.exists() {
        fs::write(
            &grammar_path,
            r#"You are a professional editor. Correct all grammar,
spelling, and punctuation errors. Preserve the original tone and style.
Do not add or remove information."#,
        )?;
    }

    let translate_path = instructions_dir.join("translate_to_french.md");
    if !translate_path.exists() {
        fs::write(
            &translate_path,
            r#"Translate the following text to French.
Keep technical terms and proper nouns in their original English form.
Maintain the original tone and formatting."#,
        )?;
    }

    let friendly_path = instructions_dir.join("friendly.md");
    if !friendly_path.exists() {
        fs::write(
            &friendly_path,
            r#"Rewrite the following text in a warm, friendly,
and conversational tone. Make it feel natural and approachable while
preserving the core message."#,
        )?;
    }

    let concise_path = instructions_dir.join("concise.md");
    if !concise_path.exists() {
        fs::write(
            &concise_path,
            r#"Shorten the following text to half its length
without losing the essential information. Be direct and concise."#,
        )?;
    }

    fs::write(marker, "")?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct InstructionInfo {
    pub name: String,
    /// A symlink: it can be edited, but not renamed or deleted.
    pub link: bool,
}

/// The `*.md` files in `dir`, sorted by name.
pub fn list_instructions(dir: &Path) -> Result<Vec<InstructionInfo>, InstructionError> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if plain_name(&name).is_ok_and(|n| n == name) && entry.path().is_file() {
            found.push(InstructionInfo {
                link: entry.file_type()?.is_symlink(),
                name,
            });
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

/// `name` as a file name inside the instructions folder, with `.md` added if it
/// is missing. Anything that could name another folder or a hidden file is
/// rejected, on every system.
pub fn plain_name(name: &str) -> Result<String, InstructionError> {
    let has_extension = name.to_lowercase().ends_with(".md");
    let stem = if has_extension {
        &name[..name.len() - 3]
    } else {
        name
    };
    let bad = stem.trim().is_empty()
        || name.len() > 200
        || name.starts_with('.')
        || name.contains("..")
        || name.contains(|c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c));
    if bad {
        return Err(InstructionError::InvalidName);
    }
    Ok(if has_extension {
        name.to_string()
    } else {
        format!("{name}.md")
    })
}

/// The path of an existing regular file in `dir` that may be renamed or removed.
fn removable(dir: &Path, name: &str) -> Result<PathBuf, InstructionError> {
    let name = plain_name(name)?;
    if name.eq_ignore_ascii_case(DEFAULT_FILE) {
        return Err(InstructionError::Protected);
    }
    let path = dir.join(name);
    let kind = fs::symlink_metadata(&path)
        .map_err(|_| InstructionError::FileNotFound(path.display().to_string()))?
        .file_type();
    if !kind.is_file() {
        return Err(InstructionError::NotPlainFile);
    }
    Ok(path)
}

/// Returns the file name used.
pub fn create_instruction(
    dir: &Path,
    name: &str,
    content: &str,
) -> Result<String, InstructionError> {
    use std::io::Write;
    let name = plain_name(name)?;
    // `create_new` also refuses a symlink, even a dangling one.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(&name))
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => InstructionError::AlreadyExists,
            _ => e.into(),
        })?;
    file.write_all(content.as_bytes())?;
    Ok(name)
}

/// Returns the new file name.
pub fn rename_instruction(dir: &Path, from: &str, to: &str) -> Result<String, InstructionError> {
    let source = removable(dir, from)?;
    let name = plain_name(to)?;
    let target = dir.join(&name);
    if fs::symlink_metadata(&target).is_ok() {
        return Err(InstructionError::AlreadyExists);
    }
    fs::rename(source, target)?;
    Ok(name)
}

pub fn delete_instruction(dir: &Path, name: &str) -> Result<(), InstructionError> {
    fs::remove_file(removable(dir, name)?)?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
pub enum InstructionError {
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
    #[error("Instruction file not found: {0}")]
    FileNotFound(String),
    #[error("Instruction file is empty: {0}")]
    EmptyFile(String),
    #[error("Use a plain file name, without folders or a leading dot")]
    InvalidName,
    #[error("A file with that name already exists")]
    AlreadyExists,
    #[error("default.md cannot be renamed or deleted; reset it instead")]
    Protected,
    #[error("Links and folders cannot be renamed or deleted here")]
    NotPlainFile,
}
