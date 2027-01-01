//! The shipped catalogue of downloadable packs, src-tauri/catalogue.json.
//! Regenerate it with scripts/make-catalogue.mjs.

use serde_json::Value;
use std::collections::HashSet;

fn catalogue() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/catalogue.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn list<'a>(value: &'a Value, key: &str) -> &'a Vec<Value> {
    let list = value[key].as_array().unwrap();
    assert!(!list.is_empty(), "{key} is empty");
    list
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    let text = value[key].as_str().unwrap_or_default();
    assert!(!text.trim().is_empty(), "no {key} in {value}");
    text
}

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|b| b"0123456789abcdef".contains(&b))
}

fn normal(code: &str) -> String {
    code.to_lowercase().replace('_', "-")
}

#[test]
fn every_pack_is_pinned_by_url_size_and_hash() {
    let catalogue = catalogue();
    let revision = text(&catalogue, "revision");
    assert!(is_hex(revision, 40), "{revision}");
    assert!(is_hex(text(&catalogue, "engine"), 40));

    let mut names = HashSet::new();
    for pack in list(&catalogue, "packs") {
        let name = text(pack, "name");
        assert!(names.insert(name), "{name} is listed twice");
        // A plain file name, which the app may join to the models folder.
        assert!(
            name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'),
            "{name}"
        );
        assert_eq!(text(pack, "file"), format!("{name}.tzf"));
        assert_eq!(
            text(pack, "url"),
            format!(
                "https://huggingface.co/TelegramMessenger/TinyASR/resolve/{revision}/models/{name}.tzf.gz"
            )
        );
        for key in ["gz_sha256", "sha256"] {
            assert!(is_hex(text(pack, key), 64), "{name} {key}");
        }
        let size = |key: &str| pack[key].as_u64().unwrap_or(0);
        assert!(size("gz_size") > 1_000_000, "{name}");
        assert!(size("size") >= size("gz_size"), "{name}");
        assert!(!list(pack, "languages").is_empty());
    }
}

#[test]
fn every_language_appears_once_with_a_name_and_an_existing_preferred_pack() {
    let catalogue = catalogue();
    let packs = list(&catalogue, "packs");
    let mut codes = HashSet::new();
    let mut names = HashSet::new();
    for language in list(&catalogue, "languages") {
        let code = text(language, "code");
        assert!(codes.insert(normal(code)), "{code} is listed twice");
        let name = text(language, "name");
        assert!(names.insert(name), "{name} is used twice");
        assert_ne!(normal(name), normal(code), "{code} has no readable name");
        text(language, "reason");

        let preferred = text(language, "pack");
        let pack = packs
            .iter()
            .find(|p| p["name"] == preferred)
            .unwrap_or_else(|| panic!("{code}: no pack {preferred}"));
        assert!(
            list(pack, "languages").iter().any(|c| c == code),
            "{preferred} does not have {code}"
        );
    }
    let in_packs: HashSet<String> = packs
        .iter()
        .flat_map(|p| list(p, "languages"))
        .map(|c| normal(c.as_str().unwrap()))
        .collect();
    assert_eq!(codes, in_packs);
}

#[test]
fn the_bundled_pack_is_preferred_for_its_languages() {
    let catalogue = catalogue();
    for code in ["en", "fa"] {
        let entry = list(&catalogue, "languages")
            .iter()
            .find(|l| l["code"] == code)
            .unwrap();
        assert_eq!(entry["pack"], "en-fa", "{code}");
    }
}
