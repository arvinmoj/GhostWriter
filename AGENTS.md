# GhostWriter: guide for coding agents

GhostWriter is a Tauri 2 tray utility for macOS, Windows and Linux. A global hotkey copies the selected text, sends it to an LLM with a Markdown instruction file, and pastes the result back. The logic is all Rust, in `src-tauri/`. There is no window or UI: `tauri.conf.json` has `"windows": []`, and `src/main.ts` is an empty placeholder that lets Vite produce `dist/`.

## Commands

Run from the repo root:

```bash
npm ci
npm run build        # Vite -> dist/; run this before any cargo or tauri command
npm run tauri dev
npm run tauri build
```

`tauri.conf.json` sets `frontendDist: ../dist` but has no `beforeDevCommand`, `beforeBuildCommand` or `devUrl`, so Tauri never builds the frontend for you.

Run from `src-tauri/` (these are the CI checks):

```bash
cargo fmt -- --check
cargo check
cargo clippy -- -D warnings
cargo test
cargo test --test api_tests       # one integration test file
cargo test config::tests          # one module's unit tests
```

There is no JavaScript test or lint script. Linux needs the apt packages listed in `.github/workflows/ci.yml`, including `libwebkit2gtk-4.1-dev` and `libxdo-dev`. CI skips changes that only touch `*.md`.

## Rust modules (`src-tauri/src/`)

| File | Role |
|---|---|
| `main.rs` | Binary entry point |
| `lib.rs` | `run()`: logging, plugins, config setup, raw-key conversion, hotkey, tray |
| `hotkey.rs` | Hotkey registration, the `process_text` pipeline, simulated keystrokes |
| `api.rs` | `ApiClient` enum over `OpenRouterClient` and `GeminiClient`; response parsing |
| `config.rs` | `Settings`, load/save, URL validation, legacy migration, key encoding |
| `instructions.rs` | Loads instruction files and creates the default and sample ones |
| `clipboard.rs` | `arboard` access through one global mutex |
| `notify.rs` | Turns error strings into notifications; falls back to a log file |
| `tray.rs`, `about.rs` | Tray menu and About dialog |

## Runtime flow

`process_text` in `hotkey.rs` runs on its own thread; the `PROCESSING` flag drops repeat presses.

1. Save the clipboard and arm `ClipboardGuard`, which restores it on every exit path.
2. Simulate copy. If the clipboard is empty or unchanged, simulate select-all and copy.
3. Reload settings and the instruction file. If the file can't be loaded, use the built-in default.
4. Decode the API key, build the client and call the API (120 s timeout).
5. Write the result to the clipboard and simulate paste.

Keep the guard and the short sleeps around copy and paste: the target app needs time to handle each keystroke. macOS uses `core-graphics`; other systems use `enigo`. Change both `#[cfg]` branches together.

## Configuration and providers

- Everything lives in `~/.config/ghostwriter/` on every OS, including Windows. macOS copies an old config from `~/Library/Application Support/ghostwriter` if no new one exists.
- Settings are re-read on each hotkey press. Changes to `hotkey` or the raw `api_key` need a restart.
- If `config.json` can't be parsed at startup, `lib.rs` **overwrites it with defaults**. Give new `Settings` fields `#[serde(default)]` (or make them `Option`) so existing configs still load.
- Paths are used literally; `$HOME`, `~` and `%APPDATA%` are not expanded.
- `provider` is `openrouter` (default) or `google`. Other OpenAI-compatible services use `openrouter` with `api_base_url` set to the full chat-completions URL. Google ignores `api_base_url`.
- An invalid `api_base_url` or `proxy_url` is dropped with a warning.

To add a provider, update `Provider` in `config.rs`, the client and `ApiClient` in `api.rs`, the `match` in `process_text`, the tests, and the README and HELP.

## Secrets and privacy

- A raw `api_key` is converted to `api_key_encrypted` at startup. This is XOR with the hostname plus base64: obfuscation, not real encryption. Changing the hostname makes the stored key unusable.
- Never log keys or user text; existing logs record character counts.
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

## Releases

- Set the same version in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`. They currently disagree: `package.json` says 0.12.0 and the other two say 1.0.0.
- Pushing a `v*` tag runs `release.yml`: builds for Linux x64, macOS arm64 and x64, and Windows x64, then a GitHub release and a Homebrew cask update. Never push a tag unless asked.
- macOS builds are ad-hoc signed by `scripts/sign_macos.sh`, which needs `TARGET` and looks under `src-tauri/target/$TARGET/`. `npm run build:macos` sets neither `TARGET` nor `--target`, so its signing step fails unless you supply both.

## Known mismatches

- Default hotkey: the code uses Ctrl+R (Cmd+R on macOS). The README and tray tooltip say Shift is included.
- The README gives `%APPDATA%\ghostwriter` for Windows; the code doesn't use it.
- The README links to `CONTRIBUTING.md`, which doesn't exist.
- `Cargo.lock` is gitignored, so dependency versions can differ between builds.
