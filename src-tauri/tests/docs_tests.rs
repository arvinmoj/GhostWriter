//! The config examples in README.md and HELP.md must load as written.

use ghostwriter_lib::config::Settings;
use std::path::PathBuf;

fn doc(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

/// Bodies of the ```json fences that contain `needle`.
fn json_blocks(text: &str, needle: &str) -> Vec<String> {
    text.split("```json\n")
        .skip(1)
        .filter_map(|rest| rest.split("\n```").next())
        .filter(|block| block.contains(needle))
        .map(str::to_string)
        .collect()
}

#[test]
fn the_whole_config_examples_load_with_dictation_on() {
    for file in ["README.md", "HELP.md"] {
        let blocks = json_blocks(&doc(file), "\"first_run\": false,\n  \"dictation\"");
        assert_eq!(blocks.len(), 1, "{file}");
        let settings: Settings = serde_json::from_str(&blocks[0]).unwrap();
        let d = settings.dictation;
        assert!(d.enabled, "{file}");
        assert_eq!(d.hotkey.modifiers, ["ctrl"], "{file}");
        assert_eq!(d.hotkey.key, "space", "{file}");
        assert_eq!((d.model.as_str(), d.language.as_str()), ("en-fa", "auto"));
    }
}

#[test]
fn the_dictation_snippets_are_valid_json_once_wrapped_in_braces() {
    for file in ["README.md", "HELP.md"] {
        let blocks = json_blocks(&doc(file), "\"dictation\": {\n  \"enabled\"");
        assert_eq!(blocks.len(), 1, "{file}");
        let wrapped = format!("{{{}}}", blocks[0]);
        let v: serde_json::Value = serde_json::from_str(&wrapped).unwrap();
        assert_eq!(v["dictation"]["enabled"], true, "{file}");
    }
}
