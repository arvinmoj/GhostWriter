<div align="center">

# GhostWriter

**Rewrite selected text with a shortcut, or dictate offline at the cursor.**

![Version](https://img.shields.io/github/v/release/arvinmoj/GhostWriter)
![License](https://img.shields.io/github/license/arvinmoj/GhostWriter)
![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)
![PRs Welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)
</div>

## Quick Start

Launch GhostWriter and choose **Settings…** from its tray or menu bar icon. Use the panel to set up a rewrite provider, edit instructions, record shortcuts, and choose a dictation language. Closing Settings leaves GhostWriter running; choose **Quit** from the tray to exit.

### Installation

**macOS:**

```bash
brew tap arvinmoj/ghostwriter
brew install --cask ghostwriter
```

**Windows:** Download the `.msi` installer from [Releases](https://github.com/arvinmoj/GhostWriter/releases).

**Linux:** Download the AppImage from [Releases](https://github.com/arvinmoj/GhostWriter/releases), then run:

```bash
chmod +x GhostWriter-*.AppImage && ./GhostWriter-*.AppImage
```

### Set up rewriting

1. In **Providers**, click **Add profile**, enter a **Name**, choose a **Provider type**, and enter the provider's **Model** ID. To make this profile active, click **Use for rewriting**, then click **Save settings**.
2. Enter the provider's **API key** and click **Save key**. Saving a new profile and saving its key are separate actions. **Test connection** sends a fixed sample to the provider when clicked, not your selected text or your instruction file.
3. In **Rewrite**, choose a Markdown file under **Instruction files** and click **Use for rewriting**. Edit it and click **Save instruction**, or give a new file a name and click **Create file**. For example: “Fix grammar and spelling. Improve clarity without changing my tone.”
4. Select text in an editable field and press **Cmd+R** on macOS or **Ctrl+R** on Windows/Linux. GhostWriter sends the text and instruction to your active provider and replaces the selection with the response. If it doesn't detect copied text, it may try Select All, so select only the text you want sent.

| Service | Provider type | Base URL |
| --- | --- | --- |
| [OpenRouter](https://openrouter.ai/) | OpenRouter / OpenAI-compatible | Leave blank for OpenRouter |
| [Google Gemini](https://aistudio.google.com/apikey) | Google Gemini | Not used |
| Another OpenAI-compatible service, such as [OpenCode Zen](https://opencode.ai/docs/zen/) | OpenRouter / OpenAI-compatible | Enter the full chat-completions URL, e.g. `https://opencode.ai/zen/v1/chat/completions` |

In **Rewrite** or **Dictation**, click **Record shortcut**, press the new combination, then click **Save settings**. Use different shortcuts for rewrite and enabled dictation. Changes saved in the panel take effect without restarting. If a shortcut is unavailable, the panel reports the error and the change isn't saved. Key and instruction actions apply separately from **Save settings**.

## Dictation (offline speech to text)

In **Settings… → Dictation**, check **Enable offline dictation**, pick your language from the list, then click **Save settings**. Put the cursor in a text field, hold **Ctrl+Space** (the default), speak, then release. The tray icon shows a red dot while recording. GhostWriter transcribes after you release, not while you speak. Dictation is off by default, uses your system's default microphone, and needs no API key.

### Choose a language

Search the list by English name, the language's own name or its code, then click the language. **English** and **Persian** are included. For any other language, GhostWriter downloads its model pack from [Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR), about 30 to 40 MB, shown before you click, then selects it. The choice takes effect at once, without **Save settings**. You can cancel or retry a download, and closing Settings doesn't stop it. It uses your **Proxy URL** if set, otherwise the system proxy.

Recognition is offline: only the download needs the internet, and your audio and text are never sent. Downloaded packs are stored in the `models` folder inside the config folder (`~/.config/ghostwriter/models/`, or `%USERPROFILE%\.config\ghostwriter\models\` on Windows). Remove one you aren't using under **Packs you downloaded or added**.

**Use Automatic** detects the language, but only among those of the current pack, which the page lists. If it guesses wrong on short phrases, choose the language directly.

Advanced: you can also put your own compatible `.tzf` pack in that `models` folder and reopen Settings. It appears under **Packs you downloaded or added**. A pack there takes precedence over a bundled one of the same name, and GhostWriter never overwrites or removes it.

Builds without dictation show that it isn't included. Dictation has been tested on Linux/X11; macOS and Windows dictation have not been verified. Wayland is not supported. See [HELP.md](HELP.md#offline-dictation) for usage and troubleshooting.

## Configuration

Use the panel for everyday changes. **Advanced** shows the version, opens the config folder, and lets you set an optional HTTP, HTTPS, or SOCKS5 proxy for rewrite API calls and connection tests. See [the full config reference](HELP.md#advanced-configjson-reference) for manual edits.

The file is `~/.config/ghostwriter/config.json` on macOS and Linux, or `%USERPROFILE%\.config\ghostwriter\config.json` on Windows. The `profiles` array stores named provider profiles, each with `id`, `name`, `provider`, `model`, `api_base_url` and `api_key_encrypted`; `active_profile` stores the active profile's ID. Old configs without those fields load as one profile.

Rewriting uses the top-level `provider`, `model`, `api_base_url` and `api_key_encrypted`. Saving in Settings mirrors the active profile into them. On load those top-level values win over conflicting profile data: if they match a saved profile, that profile becomes active (keeping the current one if it already matches); otherwise they update the named active profile, or create a default profile if the ID is missing or unknown. To switch profiles, use the panel rather than editing only `active_profile`.

### Advanced dictation example

To edit an existing file by hand, replace or add this property inside the top-level JSON object, keeping the surrounding commas valid:

```json
"dictation": {
  "enabled": true,
  "hotkey": { "modifiers": ["ctrl"], "key": "space" },
  "model": "en-fa",
  "language": "auto"
}
```

For example, here is a complete Linux config with dictation enabled and no API key. Replace the example instruction path with yours. On Windows, escape literal backslashes in JSON paths; on macOS, use `cmd` for the default rewrite shortcut.

```json
{
  "api_key_encrypted": "",
  "api_key": null,
  "provider": "openrouter",
  "model": "openai/gpt-4o-mini",
  "instruction_file": "/home/yourname/.config/ghostwriter/instructions/default.md",
  "hotkey": { "modifiers": ["ctrl"], "key": "r" },
  "proxy_url": null,
  "api_base_url": null,
  "profiles": [
    {
      "id": "profile-1",
      "name": "Default",
      "provider": "openrouter",
      "model": "openai/gpt-4o-mini",
      "api_base_url": null,
      "api_key_encrypted": ""
    }
  ],
  "active_profile": "profile-1",
  "first_run": false,
  "dictation": {
    "enabled": true,
    "hotkey": { "modifiers": ["ctrl"], "key": "space" },
    "model": "en-fa",
    "language": "auto"
  }
}
```

### Privacy and keys

The API key field is write-only: Settings shows whether a key is saved, never the saved value. Leaving it blank keeps the key; **Remove key** clears it. Despite the historical name `api_key_encrypted`, keys in `config.json` are **obfuscated, not securely encrypted**. Treat the file and backups as sensitive.

Rewrite sends your selected text and instruction to the configured endpoint. Dictation keeps audio in memory, doesn't write recordings to disk, and does not send audio or text to a provider. On Linux, dictation uses the clipboard to insert text.

## Building from Source

### Prerequisites

- [Rust](https://rustup.rs) (latest stable)
- [Node.js](https://nodejs.org) and npm; use Node 24.15+ on the Node 24 line if you also run the Settings UI tests
- Platform-specific dependencies (see [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/))
- On Linux, the packages CI installs (Debian/Ubuntu names): `libwebkit2gtk-4.1-dev build-essential curl wget file libasound2-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`. Add `pkg-config` if your system lacks it.

```bash
git clone https://github.com/arvinmoj/GhostWriter.git
cd GhostWriter
npm ci
npm run fetch-models   # needed for builds that bundle dictation models
npm run build          # builds dist/, which Tauri needs
npm run tauri build
```

`npm run fetch-models` downloads and verifies the three dictation files (`en-fa.tzf`, `silero_vad.onnx`, `tinylid.bin`) from a pinned Hugging Face revision into `src-tauri/models/`. The directory is gitignored. These three ship with the app; other languages are downloaded only when you choose them in Settings. Behind a proxy, Node 24+ can use `NODE_USE_ENV_PROXY=1`.

The compiled binary is in `src-tauri/target/release/` and the installers in `src-tauri/target/release/bundle/`. For development, run `npm run tauri dev` after building the frontend.

To check changes, run `npm run test:scripts`, `npm run test:ui`, and `npm run typecheck` at the repo root, and `cargo fmt -- --check`, `cargo check`, `cargo clippy -- -D warnings`, and `cargo test` in `src-tauri/`. Some Rust tests press keys and overwrite the clipboard; use a private display or run with `DISPLAY` and `WAYLAND_DISPLAY` unset.

### Build without dictation (MIT terms only)

```bash
npm run tauri build -- --config '{"bundle":{"resources":null}}' -- --no-default-features
```

This leaves out TinyASR, the speech libraries and the models, so `fetch-models` is not needed. Run `npm run build` first.

## Contributing

Report bugs or request features through [GitHub Issues](https://github.com/arvinmoj/GhostWriter/issues). Pull requests are welcome.

## License

GhostWriter's own source code is [MIT](LICENSE) — (c) Arvin.

**Builds with dictation are GPL-3.0.** Dictation (on by default in builds) links [TinyASR](https://github.com/dkaraush/tinyasr), which is GPL-3.0-or-later, and ships its GPL-3.0 models. Binaries and installers built that way, as a whole, are distributed under the terms of the GNU GPL version 3 or later, with no warranty, and whoever passes them on must also provide the corresponding source. Releases from v1.1.0 on attach it as `GhostWriter_<version>_source.tar.gz`. The full text is in [`src-tauri/licenses/GPL-3.0.txt`](src-tauri/licenses/GPL-3.0.txt); credits for TinyASR, its models, Silero VAD and the training data are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). To get a build under MIT terms only, [build without dictation](#build-without-dictation-mit-terms-only).

## Acknowledgments

- [Rust](https://www.rust-lang.org/) and [Tauri](https://tauri.app/)
- [TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) for offline speech recognition
- [OpenRouter](https://openrouter.ai/), [Google Gemini](https://ai.google.dev/) and [OpenCode Zen](https://opencode.ai/docs/zen/)
