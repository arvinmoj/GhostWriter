//! The instruction file operations behind the settings panel.

use ghostwriter_lib::instructions::{
    create_instruction, create_sample_instructions, delete_instruction, list_instructions,
    rename_instruction, InstructionError,
};
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

/// (the temp root, the instructions folder inside it)
fn folder() -> (TempDir, PathBuf) {
    let root = TempDir::new().unwrap();
    let dir = root.path().join("instructions");
    fs::create_dir(&dir).unwrap();
    (root, dir)
}

fn names(dir: &std::path::Path) -> Vec<String> {
    list_instructions(dir)
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect()
}

const BAD_NAMES: [&str; 10] = [
    "",
    "..",
    "../x",
    "a/b",
    "a\\b",
    "/etc/passwd",
    "C:x",
    ".hidden",
    "x..y",
    "a\nb",
];

#[test]
fn create_rename_delete_with_plain_names() {
    let (_root, dir) = folder();
    assert_eq!(create_instruction(&dir, "b", "text").unwrap(), "b.md");
    create_instruction(&dir, "فارسی.md", "متن").unwrap();
    assert_eq!(names(&dir), ["b.md", "فارسی.md"]);
    assert_eq!(rename_instruction(&dir, "b.md", "a").unwrap(), "a.md");
    assert_eq!(fs::read_to_string(dir.join("a.md")).unwrap(), "text");
    delete_instruction(&dir, "a.md").unwrap();
    assert_eq!(names(&dir), ["فارسی.md"]);
}

#[test]
fn names_that_leave_the_folder_are_rejected() {
    let (root, dir) = folder();
    create_instruction(&dir, "keep", "text").unwrap();
    fs::write(root.path().join("victim.md"), "victim").unwrap();
    for bad in BAD_NAMES.iter().chain(&["../victim", "../victim.md"]) {
        let invalid = |r: Result<(), InstructionError>| {
            assert!(matches!(r, Err(InstructionError::InvalidName)), "{bad:?}")
        };
        invalid(create_instruction(&dir, bad, "x").map(drop));
        invalid(delete_instruction(&dir, bad));
        invalid(rename_instruction(&dir, bad, "new").map(drop));
        invalid(rename_instruction(&dir, "keep.md", bad).map(drop));
    }
    assert_eq!(names(&dir), ["keep.md"]);
    assert_eq!(
        fs::read_to_string(root.path().join("victim.md")).unwrap(),
        "victim"
    );
}

#[test]
fn nothing_is_overwritten() {
    let (_root, dir) = folder();
    create_instruction(&dir, "a", "one").unwrap();
    create_instruction(&dir, "b", "two").unwrap();
    for result in [
        create_instruction(&dir, "a", "x"),
        rename_instruction(&dir, "b.md", "a"),
    ] {
        assert!(matches!(result, Err(InstructionError::AlreadyExists)));
    }
    assert_eq!(fs::read_to_string(dir.join("a.md")).unwrap(), "one");
    assert!(dir.join("b.md").exists());
}

#[test]
fn default_md_cannot_be_renamed_or_deleted() {
    let (_root, dir) = folder();
    create_instruction(&dir, "default", "text").unwrap();
    for result in [
        delete_instruction(&dir, "default.md"),
        rename_instruction(&dir, "default.md", "x").map(drop),
    ] {
        assert!(matches!(result, Err(InstructionError::Protected)));
    }
}

#[cfg(unix)]
#[test]
fn symlinks_cannot_be_used_to_reach_outside() {
    use std::os::unix::fs::symlink;
    let (root, dir) = folder();
    let victim = root.path().join("victim.md");
    fs::write(&victim, "victim").unwrap();
    symlink(&victim, dir.join("link.md")).unwrap();
    symlink(root.path().join("absent.md"), dir.join("dangling.md")).unwrap();
    create_instruction(&dir, "real", "text").unwrap();

    assert!(create_instruction(&dir, "link", "x").is_err());
    assert!(create_instruction(&dir, "dangling", "x").is_err());
    assert!(rename_instruction(&dir, "link.md", "moved").is_err());
    assert!(rename_instruction(&dir, "real.md", "link").is_err());
    assert!(rename_instruction(&dir, "real.md", "dangling").is_err());
    assert!(delete_instruction(&dir, "link.md").is_err());

    assert_eq!(fs::read_to_string(&victim).unwrap(), "victim");
    assert!(!root.path().join("absent.md").exists());
    assert!(dir.join("real.md").exists());
}

#[test]
fn a_deleted_or_renamed_sample_stays_gone_after_a_restart() {
    let root = TempDir::new().unwrap();
    create_sample_instructions(root.path()).unwrap();
    let dir = root.path().join("instructions");
    delete_instruction(&dir, "grammar.md").unwrap();
    rename_instruction(&dir, "friendly.md", "mine").unwrap();

    create_sample_instructions(root.path()).unwrap(); // the next start

    assert_eq!(
        names(&dir),
        ["concise.md", "mine.md", "translate_to_french.md"]
    );
}
