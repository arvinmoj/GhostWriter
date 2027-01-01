//! What the settings commands do. Everything runs on a temporary folder, and
//! no test reaches a real provider.

use ghostwriter_lib::config::decrypt_api_key;
use ghostwriter_lib::settings::{ApiError, Ctx, ProfileInput, SettingsUpdate, SettingsView};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const SECRET: &str = "sk-SECRET-123";

struct Fixture {
    _root: TempDir,
    ctx: Ctx,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let dir = root.path().join("ghostwriter");
        fs::create_dir_all(dir.join("instructions")).unwrap();
        fs::write(dir.join("instructions/default.md"), "improve").unwrap();
        let mut ctx = Ctx::new(dir.clone(), vec![root.path().join("models")]);
        // Never the real provider.
        ctx.gemini_url = "http://127.0.0.1:1".into();
        let fixture = Self { _root: root, ctx };
        fixture.write_config(&old_config(&dir.join("instructions/default.md")));
        fixture
    }

    fn config_path(&self) -> PathBuf {
        self.ctx.config_dir.join("config.json")
    }

    fn write_config(&self, value: &Value) {
        fs::write(self.config_path(), value.to_string()).unwrap();
    }

    fn file(&self) -> String {
        fs::read_to_string(self.config_path()).unwrap()
    }

    fn stored(&self) -> Value {
        serde_json::from_str(&self.file()).unwrap()
    }

    fn instructions(&self) -> PathBuf {
        self.ctx.config_dir.join("instructions")
    }
}

fn old_config(instruction: &Path) -> Value {
    json!({
        "api_key_encrypted": "",
        "model": "m",
        "instruction_file": instruction,
        "hotkey": {"modifiers": ["ctrl"], "key": "r"},
        "proxy_url": null,
        "api_base_url": null,
        "first_run": false
    })
}

/// What a page sends back when the user changed nothing.
fn unchanged(view: &SettingsView) -> Value {
    let mut v = serde_json::to_value(view).unwrap();
    for p in v["profiles"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("has_key");
    }
    v
}

fn update(value: Value) -> SettingsUpdate {
    serde_json::from_value(value).unwrap()
}

fn fields(error: &ApiError) -> Vec<&str> {
    error.fields.iter().map(|f| f.field.as_str()).collect()
}

/// Asserts that a result, as the page would get it, holds no key material.
fn assert_no_key(value: &impl serde::Serialize, fixture: &Fixture) {
    let text = serde_json::to_string(value).unwrap();
    assert!(!text.contains(SECRET), "{text}");
    assert!(!text.contains("api_key_encrypted"), "{text}");
    if let Some(stored) = fixture.stored()["api_key_encrypted"].as_str() {
        assert!(stored.is_empty() || !text.contains(stored), "{text}");
    }
}

/// A server that answers every request with `status` and `body`.
fn mock(status: u16, body: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let response = format!(
        "HTTP/1.1 {status} Mock\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let (mut line, mut length) = (String::new(), 0);
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap_or(0);
                }
                line.clear();
            }
            let _ = reader.read_exact(&mut vec![0; length]);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    url
}

// ---- reading and saving ----

#[test]
fn an_old_config_is_shown_as_one_profile_without_key_material() {
    let f = Fixture::new();
    let view = f.ctx.view();
    assert_eq!(view.config_error, None);
    assert_eq!(view.profiles.len(), 1);
    assert_eq!(view.active_profile, view.profiles[0].id);
    assert!(!view.profiles[0].has_key);
    assert_eq!(view.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(view.config_dir, f.ctx.config_dir);
    assert_eq!(view.dictation_available, cfg!(feature = "dictation"));
    let saved = f.ctx.save(update(unchanged(&view))).unwrap();
    assert_eq!(f.stored()["model"], "m");
    assert_eq!(saved.profiles.len(), 1);
}

#[test]
fn profiles_can_be_added_activated_and_deleted() {
    let f = Fixture::new();
    let first = f.ctx.view().profiles[0].id.clone();
    f.ctx.set_key(&first, SECRET).unwrap();

    let mut v = unchanged(&f.ctx.view());
    v["profiles"].as_array_mut().unwrap().push(json!({
        "id": "new-1", "name": "Gemini", "provider": "google", "model": "g", "api_base_url": ""
    }));
    v["active_profile"] = json!("new-1");
    let view = f.ctx.save(update(v)).unwrap();
    let second = view.active_profile.clone();
    assert!(second != "new-1" && second != first);
    assert_eq!(f.stored()["provider"], "google");
    assert_eq!(f.stored()["model"], "g");
    assert_eq!(f.stored()["api_key_encrypted"], "");
    assert_eq!(f.stored()["api_base_url"], Value::Null);
    assert!(view.profiles[0].has_key && !view.profiles[1].has_key);
    assert_no_key(&view, &f);

    // Delete the first while adding one: the new one must not inherit its key.
    let mut v = unchanged(&view);
    v["profiles"][0] = json!({
        "id": "new-1", "name": "Other", "provider": "openrouter", "model": "o",
        "api_base_url": "http://localhost:9/v1"
    });
    let view = f.ctx.save(update(v)).unwrap();
    assert_eq!(view.profiles.len(), 2);
    assert!(view.profiles.iter().all(|p| !p.has_key && p.id != first));
    assert_eq!(view.active_profile, second);
    assert!(!f
        .file()
        .contains(&ghostwriter_lib::config::encrypt_api_key(SECRET).unwrap()));
}

#[test]
fn a_rejected_save_reports_every_field_and_changes_nothing() {
    let f = Fixture::new();
    let before = f.file();
    let mut v = unchanged(&f.ctx.view());
    v["profiles"][0]["name"] = json!("  ");
    v["profiles"][0]["model"] = json!("");
    v["profiles"][0]["api_base_url"] = json!("ftp://x.test");
    v["profiles"].as_array_mut().unwrap().push(json!({
        "id": "profile-99", "name": "x", "provider": "openrouter", "model": "m", "api_base_url": "nonsense"
    }));
    v["active_profile"] = json!("nobody");
    v["proxy_url"] = json!("socks4://x.test");
    v["instruction_file"] = json!("/no/such/file.md");
    v["hotkey"] = json!({"modifiers": ["ctrl"], "key": "notakey"});
    v["dictation"]["enabled"] = json!(true);
    v["dictation"]["hotkey"] = json!({"modifiers": [], "key": "space"});
    let error = f.ctx.save(update(v)).unwrap_err();
    assert_eq!(error.code, "validation");
    let got = fields(&error);
    for field in [
        "profiles.0.name",
        "profiles.0.model",
        "profiles.0.api_base_url",
        "profiles.1.id",
        "profiles.1.api_base_url",
        "active_profile",
        "proxy_url",
        "instruction_file",
        "hotkey",
        "dictation.hotkey",
    ] {
        assert!(got.contains(&field), "{field} missing from {got:?}");
    }
    assert_eq!(f.file(), before);
}

#[test]
fn hotkeys_must_differ_when_dictation_is_on() {
    let f = Fixture::new();
    let mut v = unchanged(&f.ctx.view());
    v["dictation"]["enabled"] = json!(true);
    v["dictation"]["hotkey"] = json!({"modifiers": ["CTRL"], "key": "R"});
    let error = f.ctx.save(update(v)).unwrap_err();
    assert!(fields(&error).contains(&"dictation.hotkey"), "{error:?}");
}

#[test]
fn profiles_are_required_and_their_names_differ() {
    let f = Fixture::new();
    let mut v = unchanged(&f.ctx.view());
    v["profiles"] = json!([]);
    assert!(fields(&f.ctx.save(update(v)).unwrap_err()).contains(&"profiles"));

    let mut v = unchanged(&f.ctx.view());
    let mut copy = v["profiles"][0].clone();
    copy["id"] = json!("new-1");
    v["profiles"].as_array_mut().unwrap().push(copy);
    assert!(fields(&f.ctx.save(update(v)).unwrap_err()).contains(&"profiles.1.name"));
}

#[test]
fn an_unparsable_config_is_reported_and_never_replaced() {
    let f = Fixture::new();
    let valid = f.ctx.view();
    fs::write(f.config_path(), "{ oops").unwrap();

    let view = f.ctx.view();
    assert!(view.config_error.as_deref().unwrap().contains("line 1"));
    let errors = [
        f.ctx.save(update(unchanged(&valid))).unwrap_err(),
        f.ctx.set_key("profile-1", SECRET).unwrap_err(),
        f.ctx.remove_key("profile-1").unwrap_err(),
        f.ctx.select_instruction("default.md").unwrap_err(),
        f.ctx.delete_instruction("default.md").unwrap_err(),
        f.ctx.create_instruction("new", "text").unwrap_err(),
    ];
    assert!(!f.instructions().join("new.md").exists());
    for error in errors {
        assert_eq!(error.code, "config_unreadable", "{error:?}");
    }
    assert_eq!(f.file(), "{ oops");
}

// ---- keys ----

#[test]
fn a_key_is_stored_obfuscated_kept_when_blank_and_removed_on_request() {
    let f = Fixture::new();
    let id = f.ctx.view().active_profile;
    let view = f.ctx.set_key(&id, &format!("  {SECRET}\n")).unwrap();
    assert!(view.profiles[0].has_key);
    assert_no_key(&view, &f);
    assert!(!f.file().contains(SECRET));
    let stored = f.stored()["api_key_encrypted"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(decrypt_api_key(&stored).unwrap(), SECRET);

    f.ctx.set_key(&id, "   ").unwrap();
    assert_eq!(f.stored()["api_key_encrypted"], json!(stored));
    f.ctx.save(update(unchanged(&f.ctx.view()))).unwrap();
    assert_eq!(f.stored()["api_key_encrypted"], json!(stored));

    let view = f.ctx.remove_key(&id).unwrap();
    assert!(!view.profiles[0].has_key);
    assert_eq!(f.stored()["api_key_encrypted"], "");
    assert_eq!(f.stored()["profiles"][0]["api_key_encrypted"], "");

    let error = f.ctx.set_key("nobody", SECRET).unwrap_err();
    assert_eq!(error.code, "not_found");
    assert_no_key(&error, &f);
    let error = f.ctx.set_key(&id, &format!("{SECRET}\u{7}x")).unwrap_err();
    assert_eq!(fields(&error), ["api_key"]);
    assert_no_key(&error, &f);
}

#[test]
fn a_raw_key_typed_into_the_file_is_never_shown_and_is_converted_on_save() {
    let f = Fixture::new();
    let mut config = old_config(&f.instructions().join("default.md"));
    config["api_key"] = json!(SECRET);
    f.write_config(&config);
    let view = f.ctx.view();
    assert!(view.profiles[0].has_key);
    let text = serde_json::to_string(&view).unwrap();
    assert!(!text.contains(SECRET), "{text}");
    f.ctx.save(update(unchanged(&view))).unwrap();
    assert!(!f.file().contains(SECRET));
    assert_ne!(f.stored()["api_key_encrypted"], "");
}

// ---- test connection ----

fn input(provider: &str, base: Option<&str>, id: &str) -> ProfileInput {
    serde_json::from_value(json!({
        "id": id, "name": "n", "provider": provider, "model": "m", "api_base_url": base
    }))
    .unwrap()
}

#[tokio::test]
async fn a_connection_test_uses_the_stored_or_the_typed_key() {
    let mut f = Fixture::new();
    let id = f.ctx.view().active_profile;
    let ok = mock(200, r#"{"choices":[{"message":{"content":"hi"}}]}"#);
    let openrouter = input("openrouter", Some(&ok), &id);
    let missing = f.ctx.test_connection(&openrouter, None, None).await;
    assert_eq!(fields(&missing.unwrap_err()), ["api_key"]);
    f.ctx
        .test_connection(&openrouter, Some(SECRET), None)
        .await
        .unwrap();
    f.ctx.set_key(&id, SECRET).unwrap();
    f.ctx
        .test_connection(&openrouter, None, None)
        .await
        .unwrap();

    f.ctx.gemini_url = mock(
        200,
        r#"{"candidates":[{"content":{"parts":[{"text":"hi"}]}}]}"#,
    );
    f.ctx
        .test_connection(&input("google", None, &id), None, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn connection_errors_never_contain_the_key() {
    let mut f = Fixture::new();
    let id = f.ctx.view().active_profile;
    f.ctx.set_key(&id, SECRET).unwrap();
    let google = input("google", None, &id);

    // Refused connection: reqwest would quote the URL, which holds the key.
    let mut errors = vec![f.ctx.test_connection(&google, None, None).await];
    for (status, body) in [
        (401, format!("bad key {SECRET}")),
        (200, format!(r#"{{"candidates":"{SECRET}"}}"#)),
        (200, "not json".to_string()),
    ] {
        f.ctx.gemini_url = mock(status, &body);
        errors.push(f.ctx.test_connection(&google, None, None).await);
    }
    let echo = mock(500, &format!("{SECRET} {}", "x".repeat(5000)));
    errors.push(
        f.ctx
            .test_connection(&input("openrouter", Some(&echo), &id), None, None)
            .await,
    );
    for result in errors {
        let error = result.unwrap_err();
        assert_eq!(error.code, "connection", "{error:?}");
        assert!(error.message.len() < 600, "{}", error.message.len());
        assert_no_key(&error, &f);
    }
}

#[tokio::test]
async fn a_connection_test_validates_its_input_first() {
    let f = Fixture::new();
    let bad = input("openrouter", Some("ftp://x"), "new-1");
    let error = f
        .ctx
        .test_connection(&bad, Some(SECRET), Some("nonsense"))
        .await
        .unwrap_err();
    assert_eq!(error.code, "validation");
    assert_eq!(fields(&error), ["api_base_url", "proxy_url"]);
}

// ---- instructions ----

#[test]
fn instructions_can_be_managed_and_the_selection_follows_a_rename() {
    let f = Fixture::new();
    f.ctx.create_instruction("mine", "do it").unwrap();
    let list = f.ctx.select_instruction("mine.md").unwrap();
    assert_eq!(list.selected_name.as_deref(), Some("mine.md"));
    assert_eq!(f.ctx.read_instruction(None).unwrap().content, "do it");

    let list = f.ctx.rename_instruction("mine.md", "better").unwrap();
    assert_eq!(list.selected_name.as_deref(), Some("better.md"));
    assert_eq!(list.selected, f.instructions().join("better.md"));

    let error = f.ctx.delete_instruction("better.md").unwrap_err();
    assert_eq!(error.code, "instruction");

    f.ctx
        .save_instruction(Some("default.md"), "changed")
        .unwrap();
    f.ctx.reset_default_instruction().unwrap();
    assert_eq!(
        f.ctx.read_instruction(Some("default.md")).unwrap().content,
        ghostwriter_lib::instructions::default_instruction()
    );
    f.ctx.select_instruction("default.md").unwrap();
    let list = f.ctx.delete_instruction("better.md").unwrap();
    let names: Vec<_> = list.files.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["default.md"]);
}

#[test]
fn a_selected_file_outside_the_folder_can_be_read_and_edited() {
    let f = Fixture::new();
    let outside = f.ctx.config_dir.join("outside.md");
    fs::write(&outside, "one").unwrap();
    f.write_config(&old_config(&outside));
    f.ctx.save(update(unchanged(&f.ctx.view()))).unwrap();
    assert_eq!(f.ctx.instructions().unwrap().selected_name, None);
    f.ctx.save_instruction(None, "two").unwrap();
    assert_eq!(fs::read_to_string(&outside).unwrap(), "two");
}

/// Otherwise a compromised page could read and overwrite any of the user's files.
#[test]
fn a_save_cannot_select_a_file_outside_the_instructions_folder() {
    let f = Fixture::new();
    let outside = f.ctx.config_dir.join("private.txt");
    fs::write(&outside, "private").unwrap();
    let hidden = f.instructions().join(".hidden.md");
    fs::write(&hidden, "hidden").unwrap();
    let before = f.file();
    let dotted = f.instructions().join("../private.txt");
    for target in [&outside, &dotted, &hidden] {
        let mut v = unchanged(&f.ctx.view());
        v["instruction_file"] = json!(target);
        let error = f.ctx.save(update(v)).unwrap_err();
        assert_eq!(fields(&error), ["instruction_file"], "{target:?}");
    }
    assert_eq!(f.file(), before);
    assert_eq!(f.ctx.read_instruction(None).unwrap().content, "improve");

    f.ctx.create_instruction("mine", "do it").unwrap();
    let mut v = unchanged(&f.ctx.view());
    v["instruction_file"] = json!(f.instructions().join("mine.md"));
    f.ctx.save(update(v)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_file_selected_through_a_link_cannot_be_deleted_and_is_followed() {
    let f = Fixture::new();
    f.ctx.create_instruction("real", "text").unwrap();
    let link = f.ctx.config_dir.join("link.md");
    std::os::unix::fs::symlink(f.instructions().join("real.md"), &link).unwrap();
    f.write_config(&old_config(&link));

    assert!(f.ctx.delete_instruction("real.md").is_err());
    let list = f.ctx.rename_instruction("real.md", "moved").unwrap();
    assert_eq!(list.selected, f.instructions().join("moved.md"));
}

#[test]
fn config_json_cannot_be_read_or_written_as_an_instruction() {
    let f = Fixture::new();
    let id = f.ctx.view().active_profile;
    f.ctx.set_key(&id, SECRET).unwrap();
    let before = f.file();

    let mut v = unchanged(&f.ctx.view());
    v["instruction_file"] = json!(f.config_path());
    let error = f.ctx.save(update(v)).unwrap_err();
    assert_eq!(fields(&error), ["instruction_file"]);

    // Edited into the file by hand, or reached through a link.
    let mut config = f.stored();
    config["instruction_file"] = json!(f.config_path());
    f.write_config(&config);
    let mut errors = vec![
        f.ctx.read_instruction(None).unwrap_err(),
        f.ctx.save_instruction(None, "x").unwrap_err(),
    ];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(f.config_path(), f.instructions().join("c.md")).unwrap();
        errors.push(f.ctx.read_instruction(Some("c.md")).unwrap_err());
        errors.push(f.ctx.save_instruction(Some("c.md"), "x").unwrap_err());
    }
    for error in errors {
        assert_no_key(&error, &f);
    }
    assert_eq!(
        f.stored()["api_key_encrypted"],
        serde_json::from_str::<Value>(&before).unwrap()["api_key_encrypted"]
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_config_json_is_not_an_instruction_either() {
    let f = Fixture::new();
    let real = f.ctx.config_dir.join("dotfiles.json");
    fs::rename(f.config_path(), &real).unwrap();
    std::os::unix::fs::symlink(&real, f.config_path()).unwrap();
    for target in [f.config_path(), real] {
        let mut v = unchanged(&f.ctx.view());
        v["instruction_file"] = json!(target);
        let error = f.ctx.save(update(v)).unwrap_err();
        assert_eq!(fields(&error), ["instruction_file"], "{target:?}");
    }
}

#[test]
fn instruction_errors_name_the_field_and_leave_files_alone() {
    let f = Fixture::new();
    for (error, field) in [
        (f.ctx.create_instruction("../x", "t"), "name"),
        (f.ctx.create_instruction("default", "t"), "name"),
        (f.ctx.create_instruction("empty", "  "), "content"),
        (
            f.ctx
                .save_instruction(Some("default.md"), "")
                .map(|()| unreachable!()),
            "content",
        ),
    ]
    .map(|(result, field)| (result.unwrap_err(), field))
    {
        assert_eq!(fields(&error), [field], "{error:?}");
    }
    assert!(f.ctx.save_instruction(Some("../config.json"), "t").is_err());
    assert!(f.ctx.read_instruction(Some("../config.json")).is_err());
    assert!(f.ctx.save_instruction(Some("absent.md"), "t").is_err());
    assert!(!f.instructions().join("absent.md").exists());
    assert_eq!(
        fs::read_to_string(f.instructions().join("default.md")).unwrap(),
        "improve"
    );
}

// ---- dictation packs ----

#[cfg(feature = "dictation")]
mod packs {
    use super::*;

    /// A context that sees the real packs, or None (with a message).
    fn real() -> Option<Fixture> {
        let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("models");
        if !models.join("en-fa.tzf").is_file() {
            let _ = writeln!(std::io::stderr(), "SKIPPED: run `npm run fetch-models`");
            return None;
        }
        let mut f = Fixture::new();
        f.ctx.model_dirs.push(models);
        Some(f)
    }

    fn with_dictation(f: &Fixture, model: &str, language: &str) -> Value {
        let mut v = unchanged(&f.ctx.view());
        v["dictation"] = json!({
            "enabled": true, "hotkey": {"modifiers": ["ctrl"], "key": "space"},
            "model": model, "language": language
        });
        v
    }

    #[test]
    fn packs_and_their_languages_come_from_the_files() {
        let Some(f) = real() else { return };
        let user = f.ctx.model_dirs[0].clone();
        fs::create_dir_all(&user).unwrap();
        fs::write(user.join("broken.tzf"), "junk").unwrap();
        let names: Vec<_> = f.ctx.packs().unwrap();
        let names: Vec<_> = names.iter().map(|p| (p.name.as_str(), p.user)).collect();
        assert_eq!(names, [("broken", true), ("en-fa", false)]);

        let languages = f.ctx.languages("en-fa").unwrap();
        assert_eq!(languages.languages, ["en", "fa"]);
        assert!(languages.auto);
        for language in ["auto", "en", "fa"] {
            f.ctx
                .save(update(with_dictation(&f, "en-fa", language)))
                .unwrap();
            assert_eq!(f.stored()["dictation"]["language"], language);
        }
    }

    #[test]
    fn an_unsupported_language_or_a_bad_pack_is_a_field_error() {
        let Some(f) = real() else { return };
        let user = f.ctx.model_dirs[0].clone();
        fs::create_dir_all(&user).unwrap();
        fs::write(user.join("junk.tzf"), "junk").unwrap();
        let real_pack = f.ctx.model_dirs[1].join("en-fa.tzf");
        let mut head = vec![0; 100_000];
        fs::File::open(real_pack)
            .unwrap()
            .read_exact(&mut head)
            .unwrap();
        fs::write(user.join("cut.tzf"), head).unwrap();

        let before = f.file();
        let error = f
            .ctx
            .save(update(with_dictation(&f, "en-fa", "de")))
            .unwrap_err();
        assert_eq!(fields(&error), ["dictation.language"]);
        assert!(error.fields[0].message.contains("auto, en, fa"));
        for pack in ["junk", "cut", "absent", "../x"] {
            let error = f
                .ctx
                .save(update(with_dictation(&f, pack, "auto")))
                .unwrap_err();
            assert_eq!(fields(&error), ["dictation.model"], "{pack}: {error:?}");
            let error = f.ctx.languages(pack).unwrap_err();
            assert_eq!(error.code, "models", "{pack}");
            assert!(error.message.contains(pack), "{}", error.message);
        }
        assert_eq!(f.file(), before);
    }

    #[test]
    fn a_missing_pack_does_not_block_other_settings_while_dictation_is_off() {
        let f = Fixture::new();
        let mut v = unchanged(&f.ctx.view());
        v["profiles"][0]["model"] = json!("other");
        f.ctx.save(update(v)).unwrap();
        assert_eq!(f.stored()["model"], "other");
    }
}
