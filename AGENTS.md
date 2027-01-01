# GhostWriter: guide for coding agents

GhostWriter is a Tauri 2 tray utility for macOS, Windows and Linux. A global hotkey copies the selected text, sends it to an LLM with a Markdown instruction file, and pastes the result back. A second hotkey does offline dictation: hold it, speak, release, and the text appears at the cursor. The logic is Rust, in `src-tauri/`. The only window is Settings, created on demand from the tray (`"windows": []` in `tauri.conf.json` is intentional); its page is plain TypeScript in `src/` and `index.html`.

## Commands

Run from the repo root:

```bash
npm ci
npm run fetch-models # dictation models -> src-tauri/models/ (gitignored)
npm run build        # Vite -> dist/; run this before any cargo or tauri command
npm run tauri dev
npm run tauri build
npm run test:scripts # tests for the model download and catalogue scripts
npm run test:ui      # settings page tests with mocked commands
npm run typecheck
```

`tauri.conf.json` sets `frontendDist: ../dist` but has no `beforeDevCommand`, `beforeBuildCommand` or `devUrl`, so Tauri never builds the frontend for you. It bundles the models as resources, so cargo and tauri commands fail without them.

Dictation is the default-on cargo feature `dictation`. To build without it:

```bash
npm run tauri build -- --config '{"bundle":{"resources":null}}' -- --no-default-features
```

If you touch code behind the feature, also run `cargo clippy --no-default-features -- -D warnings`.

Run from `src-tauri/` (these are the CI checks):

```bash
cargo fmt -- --check
cargo check
cargo clippy -- -D warnings
cargo test
cargo test --test api_tests       # one integration test file
cargo test config::tests          # one module's unit tests
```

There is no JavaScript lint script. Linux needs the apt packages listed in `.github/workflows/ci.yml`, including `libwebkit2gtk-4.1-dev`, `libxdo-dev` and `libasound2-dev`. CI skips changes that only touch `*.md`.

## Rust modules (`src-tauri/src/`)

| File | Role |
|---|---|
| `main.rs` | Binary entry point |
| `lib.rs` | `run()`: logging, plugins, config setup, raw-key conversion, hotkeys, tray |
| `hotkey.rs` | Hotkey registration, the `process_text` pipeline, simulated keystrokes |
| `api.rs` | `ApiClient` enum over `OpenRouterClient` and `GeminiClient`; response parsing |
| `config.rs` | `Settings`, load/save, URL validation, legacy migration, key encoding |
| `instructions.rs` | Loads instruction files and creates the default and sample ones |
| `clipboard.rs` | `arboard` access through one global mutex |
| `notify.rs` | Turns error strings into notifications; falls back to a log file |
| `hold_to_talk.rs` | Dictation hotkey: records while held, then transcribes and inserts |
| `audio.rs` | Microphone capture (`cpal`), 16 kHz mono conversion, 5-minute limit |
| `dictation.rs` | TinyASR `Engine` on a worker thread; model lookup and language choice |
| `insert.rs` | Puts dictated text at the cursor |
| `tray.rs`, `about.rs` | Tray menu, recording mark and About dialog |
| `settings.rs`, `commands.rs` | Settings logic and validation; the Tauri commands over it |
| `window.rs` | The settings window; closing it leaves the app running |
| `live.rs` | Registers hotkeys and the engine, and replaces them when settings change |
| `languages.rs`, `languages/download.rs` | Dictation language list; downloads, verifies, installs and removes packs |

## Runtime flow

### Rewrite

`process_text` in `hotkey.rs` runs on its own thread; the `PROCESSING` flag drops repeat presses.

1. Save the clipboard and arm `ClipboardGuard`, which restores it on every exit path.
2. Simulate copy. If the clipboard is empty or unchanged, simulate select-all and copy.
3. Reload settings and the instruction file. If the file can't be loaded, use the built-in default.
4. Decode the API key, build the client and call the API (120 s timeout).
5. Write the result to the clipboard and simulate paste.

Keep the guard and the short sleeps around copy and paste: the target app needs time to handle each keystroke. macOS uses `core-graphics`; other systems use `enigo`. Change both `#[cfg]` branches together.

### Dictation

1. Pressing the hotkey takes `PROCESSING` through `Busy`, so dictation and rewrite never overlap, and opens the default microphone.
2. Releasing it closes the microphone. The whole recording is transcribed at once; there is no live text.
3. `insert.rs` waits for the modifiers to be released, then inserts. Silence and recordings under 0.5 s insert nothing.

Linux pastes with Shift+Insert, then restores the clipboard and the primary selection. Don't switch it to typing: with IBus running, GTK 3 apps receive fast Persian keystrokes out of order. macOS and Windows type the text. Only Linux on X11 has been tested; Wayland is not supported.

## Configuration and providers

- Everything lives in `~/.config/ghostwriter/` on every OS, including Windows. macOS copies an old config from `~/Library/Application Support/ghostwriter` if no new one exists.
- Settings are re-read on each rewrite. Changes saved in the window apply at once; hand edits to `hotkey`, `dictation` or the raw `api_key` need a restart.
- `profiles` holds the named providers. The top-level provider, model, URL and key are what rewriting uses; they mirror the active profile and win over it on load.
- `choose_language` writes `dictation.model` and `dictation.language` at once; the page saves with `keep_language: true` so that Save never undoes it.
- If `config.json` can't be parsed at startup, the app runs on defaults for that session and notifies the user. The file is left unchanged, and `save_settings_at` refuses to replace a file that doesn't parse. Give new `Settings` fields `#[serde(default)]` (or make them `Option`) so existing configs still load.
- `dictation` is optional: `enabled` (default `false`), `hotkey` (Ctrl+Space), `model` (`en-fa`) and `language` (`auto`, or a code such as `fa`). An invalid hotkey, or one equal to the rewrite hotkey, turns off dictation only.
- Model files are looked up in `~/.config/ghostwriter/models/` first, then in the bundled resources.
- Paths are used literally; `$HOME`, `~` and `%APPDATA%` are not expanded.
- `provider` is `openrouter` (default) or `google`. Other OpenAI-compatible services use `openrouter` with `api_base_url` set to the full chat-completions URL. Google ignores `api_base_url`.
- An invalid `api_base_url` or `proxy_url` is dropped with a warning.

To add a provider, update `Provider` in `config.rs`, the client and `ApiClient` in `api.rs`, the `match` in `process_text`, the tests, and the README and HELP.

## Secrets and privacy

- A raw `api_key` is converted to `api_key_encrypted` at startup. This is XOR with the hostname plus base64: obfuscation, not real encryption. Changing the hostname makes the stored key unusable.
- Never log keys, user text, transcripts or audio; existing logs record durations and character counts. Keep recordings in memory only.
- `lib.rs` limits `enigo` to warnings because its debug logs contain the text it types.
- Recognition must not use the network. Models are downloaded only by `fetch-models` at build time and, after a click in Settings, by `languages/download.rs` from the pinned URLs in `catalogue.json`.
- Never send a stored key to the settings page; commands return only whether one exists.
- A new command must be listed in `build.rs`, `commands.rs` and `capabilities/settings.json`.
- The Gemini key is in the request URL, so don't log that URL or raw `reqwest` errors.
- API error bodies and proxy URLs are currently logged. Don't extend that pattern.
- Don't read or print a developer's real `config.json`.

## Conventions

- `config`, `clipboard` and `instructions` use `thiserror` enums; `api` and `hotkey` return `Result<_, String>`.
- `notify::classify` matches on error text, and order matters. If you reword an error, check `classify` and its tests.
- Startup failures are logged and startup continues.
- Pipeline logs use `[STEP n]` prefixes.
- Commits follow Conventional Commits, e.g. `feat(api): ...`.

## Tests

- Unit tests sit in `#[cfg(test)] mod tests` in each module. Integration tests in `src-tauri/tests/` use the `ghostwriter_lib` crate.
- Use `tempfile` and the `*_at(path)` helpers in `config.rs`, never the real config directory.
- Clipboard tests use `#[serial]` and return early on Linux without `DISPLAY`. With a display, they overwrite the real clipboard.
- `test_simulate_only_copy_is_callable` in `hotkey.rs` can send a real copy keystroke to the focused app.
- API tests must not call real providers.
- `dictation_tests.rs` uses the real models and skips itself, with a message, if they are missing.
- `docs_tests.rs` loads the dictation JSON examples in README and HELP, so keep them valid.
- `languages_tests.rs` uses a local mock server. `languages_real.rs` is ignored and downloads from Hugging Face; run it with a temporary HOME.
- `scripts/test-audio-e2e.sh`, `test-dictation-e2e.sh`, `test-hotkeys-e2e.sh` and `test-settings-window-e2e.sh` (Linux) start their own private audio server and display. Run the ignored tests only through these scripts.

## Releases

- Set the same version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, then run `cargo check` to update `src-tauri/Cargo.lock`.
- Write `.github/release-notes/v<version>.md` before tagging; the release fails without it.
- Run the Release workflow by hand on `main` first. It builds everything and publishes nothing.
- Linux installers are built on `ubuntu-24.04`, not `ubuntu-latest`: a newer glibc there stops them from starting on 24.04.
- Pushing a `v*` tag runs `release.yml`: builds for Linux x64, macOS arm64 and x64, and Windows x64, then a GitHub release and a Homebrew cask update. Never push a tag unless asked.
- macOS builds are ad-hoc signed by `scripts/sign_macos.sh`, which needs `TARGET` and looks under `src-tauri/target/$TARGET/`. `npm run build:macos` sets neither `TARGET` nor `--target`, so its signing step fails unless you supply both.
- Builds with dictation link TinyASR and ship its models, so they are distributed under GPL-3.0 terms; the source stays MIT. Whoever publishes one must also provide the corresponding source; `release.yml` attaches it, packed by `scripts/make-source-archive.sh`. `Cargo.lock` is committed so that it matches the installers. See `THIRD-PARTY-NOTICES.md`.
