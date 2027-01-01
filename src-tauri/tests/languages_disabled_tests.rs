//! A build without dictation refuses every language command.
#![cfg(not(feature = "dictation"))]

use ghostwriter_lib::settings::Ctx;
use tempfile::TempDir;

#[test]
fn every_language_command_is_refused_and_nothing_is_written() {
    let root = TempDir::new().unwrap();
    let ctx = Ctx::new(root.path().join("config"), vec![root.path().join("models")]);
    for code in [
        ctx.list_languages().map(drop).unwrap_err().code,
        ctx.choose_language("fr").map(drop).unwrap_err().code,
        ctx.download_status().map(drop).unwrap_err().code,
        ctx.cancel_download().map(drop).unwrap_err().code,
        ctx.remove_language_pack("fr-de")
            .map(drop)
            .unwrap_err()
            .code,
    ] {
        assert_eq!(code, "unavailable");
    }
    ctx.stop_download();
    ctx.remove_leftover_downloads();
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}
