<div align="center">

# GhostWriter

**No more copy-pasting to browsers — just type, trigger, and transform.**

![Version](https://img.shields.io/github/v/release/arvinmoj/GhostWriter)
![License](https://img.shields.io/github/license/arvinmoj/GhostWriter)
![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)
![PRs Welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)
</div>

## ✨ Highlights

- **System-wide** — Works in every app: email, code editors, chat, documents
- **Zero UI** — Pure keyboard shortcuts, no context switching
- **Custom instructions** — Drop a `.md` file to define how AI transforms your text
- **Multi-provider** — GPT-4, Claude, Llama via OpenRouter; Google Gemini directly; Big Pickle (free) via OpenCode Zen
- **Auto-encryption** — Drop a raw API key in config; GhostWriter encrypts it on next startup
- **Privacy-first** — Your API key stays encrypted locally, zero telemetry
- **Offline dictation** — Hold `Ctrl+Space`, speak, release: the text appears at the cursor. Speech recognition runs on your computer (English and Persian). Off until you enable it; see [Dictation](#dictation-offline-speech-to-text)
- **Lightweight** — Built with Tauri + Rust, minimal memory footprint

## Table of Contents

- [About GhostWriter](#about-ghostwriter)
- [Quick Start](#quick-start)
- [Features](#features)
- [Screenshots](#screenshots)
- [Dictation](#dictation-offline-speech-to-text)
- [Usage Examples](#usage-examples)
- [Configuration](#configuration)
- [Building from Source](#building-from-source)
- [Contributing](#contributing)
- [License](#license)
- [Acknowledgments](#acknowledgments)

## About GhostWriter

GhostWriter is a **background utility** that lets you refine, rewrite, or translate text **anywhere** on your computer — without ever leaving the app you're working in.

Highlight text, press a hotkey, and AI-powered instructions transform it on the spot. No browser tabs. No copy-paste. No interruption.

Whether you're fixing grammar in an email, translating code comments, or making your writing more concise, GhostWriter puts AI-powered text transformation at your fingertips — exactly where you need it.

## 🚀 Quick Start

### Installation

**macOS:**
```bash
brew tap arvinmoj/ghostwriter
brew install --cask ghostwriter
```

**Windows:**
Download the `.msi` installer from [Releases](https://github.com/arvinmoj/GhostWriter/releases)

**Linux:**
```bash
chmod +x GhostWriter-*.AppImage && ./GhostWriter-*.AppImage
```

### Setup (30 seconds)

**Option 1 — OpenRouter** (GPT-4, Claude, Llama, etc.):
1. **Get an API key** → [OpenRouter.ai](https://openrouter.ai) (one key for 200+ models)
2. **Edit the config file** → Add your API key (see [Configuration](#configuration) below)
3. **Go** → Highlight text anywhere and press your hotkey

**Option 2 — OpenCode Zen** (Big Pickle is **free**):
1. **Get an API key** → [opencode.ai/zen](https://opencode.ai/zen) (free tier available)
2. **Configure** — set `api_base_url` and `model` in your config (see Configuration section)
3. **Launch GhostWriter** and start transforming text instantly — no API costs

**Option 3 — Google Gemini Direct** (free tier available):
1. **Get an API key** → [aistudio.google.com/apikey](https://aistudio.google.com/apikey)
2. **Configure** — set `provider: "google"` and `model: "gemini-2.5-flash"` in your config
3. **Go** — no base URL needed, works directly with Google's API

Create an instruction file `~/ghost-instructions.md`:
```markdown
Fix grammar and spelling mistakes. Improve clarity. Keep the original tone.
```

### Usage

| Step | Action |
|------|--------|
| **1** | Select any text in any application |
| **2** | Press `Cmd + Shift + R` (macOS) / `Ctrl + Shift + R` (Windows/Linux) |
| **3** | GhostWriter reads your selection and sends it to AI with your instructions |
| **4** | Transformed text replaces your original selection — instantly |

## 🎯 Features

### System-Wide Text Transformation
Works in **every text field** across your OS — email clients, IDEs, browsers, chat apps, documents, terminal editors.

### Custom Instruction Files
Your instruction file is a plain Markdown (`.md`) file that tells the AI **how** to process your text. Create as many as you want and switch between them.

| File | What it does |
|------|-------------|
| `grammar.md` | "Fix grammar and spelling while preserving tone." |
| `translate.md` | "Translate this to French. Keep technical terms in English." |
| `friendly.md` | "Rewrite this in a warm, conversational tone." |
| `concise.md` | "Shorten this to half the length without losing key points." |
| `code-review.md` | "Review for bugs, performance issues, and security vulnerabilities." |

### Multi-Provider Support

**OpenRouter** — 200+ models, one API key:
- OpenAI: GPT-4, GPT-5 series
- Anthropic: Claude Opus 4, Sonnet 4
- Google: Gemini 3 Pro, Gemini 3 Flash
- Meta: Llama 3, 4
- And many more...

**Google Gemini Direct** — Use Gemini models without a third-party hub:
- Gemini 2.5 Flash — Fast, free tier (10-15 RPM)
- Gemini 2.5 Pro — Most capable Google model
- Gemini 2.0 Flash-Lite — Ultra-cheap (deprecated Mar 2026)
- No `api_base_url` needed — uses Google's native API

**OpenCode Zen** — Curated provider with free models:
- [Big Pickle](https://opencode.ai/docs/zen/) — **Free** (limited time), 200K context
- DeepSeek V4 Flash Free — Free
- MiMo-V2.5 Free, Nemotron 3 Ultra Free
- Plus paid models: Claude, GPT, Gemini, Qwen, and more

## Dictation (offline speech to text)

Hold a hotkey, speak, release. GhostWriter turns what you said into text and types it where the cursor is. It uses the [TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) speech models, runs on your computer, and needs no API key. It understands **English and Persian** (Farsi). It is **off until you enable it**.

> **Status.** Tested on Linux with an X11 session (hold, speak, release, text inserted) on a private display with test audio. **Not tested** with a real microphone and desktop session, and **not tested on macOS or Windows**; the code for them is there but unproven. **Wayland is not supported.**

### Quick start

1. Install GhostWriter and start it once, so that it creates `config.json` in `~/.config/ghostwriter/` (on every system, Windows included: `C:\Users\you\.config\ghostwriter\`). The Linux packages (`.deb`, AppImage) were checked to contain the models; the macOS and Windows installers should, but that was not checked. See [Building from Source](#building-from-source) if you build it yourself.
2. Add a `dictation` block to `config.json` (watch the comma after the entry before it):

```json
"dictation": {
  "enabled": true,
  "hotkey": { "modifiers": ["ctrl"], "key": "space" },
  "model": "en-fa",
  "language": "auto"
}
```

   The file as a whole looks like this (your own values for the other fields stay as they are):

```json
{
  "api_key_encrypted": "",
  "api_key": null,
  "provider": "openrouter",
  "model": "openai/gpt-4o-mini",
  "instruction_file": "/home/yourname/.config/ghostwriter/instructions/default.md",
  "hotkey": { "modifiers": ["ctrl", "shift"], "key": "r" },
  "proxy_url": null,
  "api_base_url": null,
  "first_run": false,
  "dictation": {
    "enabled": true,
    "hotkey": { "modifiers": ["ctrl"], "key": "space" },
    "model": "en-fa",
    "language": "auto"
  }
}
```

3. Quit GhostWriter from the tray menu and start it again. Changes to the `dictation` block only take effect at start-up.
4. Put the cursor in any text field. **Hold `Ctrl+Space`, speak, release.** The text appears at the cursor, a fraction of a second after you let go (0.3 to 0.45 s for short sentences in the Linux tests). While you hold the keys the microphone is on and the tray icon shows a red dot.

The models load in the background after start-up. If you dictate before they are ready, the text arrives when loading ends.

Behaviour to know about:
- The whole recording is transcribed when you release the keys. There is no live text while you speak.
- Silence, and taps shorter than half a second, insert nothing. A recording stops by itself after 5 minutes.
- The default microphone of the system is used. There is no setting to pick another one.
- GhostWriter waits until you have let go of Ctrl, Shift, Alt and Super (up to 5 seconds) before it inserts, so the keys you hold do not turn the text into shortcuts.
- A dictation press is ignored while a rewrite (the other hotkey) is running, and the other way round.
- On Linux the text is inserted with Shift+Insert from the clipboard and the primary selection, which works in terminals as well. Both are restored afterwards, so the clipboard is left as it was. If inserting fails, the text stays on the clipboard and you get a notification. On macOS and Windows the text is typed as keystrokes (untested).

### Settings

All inside the `dictation` object. Every field is optional; a missing one takes the default. A config file without the block works as before, with dictation off.

| Field | Default | Meaning |
|-------|---------|---------|
| `enabled` | `false` | Turns dictation on. |
| `hotkey.modifiers` | `["ctrl"]` | Modifier keys: `ctrl`, `alt` (or `option`), `shift`, `cmd` (or `super`). |
| `hotkey.key` | `"space"` | The main key: a letter, a digit, `space`, `f1` to `f24`, `enter`, and so on. |
| `model` | `"en-fa"` | Name of the speech model pack: the file `<model>.tzf`. |
| `language` | `"auto"` | `"auto"` detects English or Persian for each recording. Or force one language: `"en"` or `"fa"`. |

**Change the hotkey.** Edit `dictation.hotkey` and restart. Use at least one modifier so that normal typing is not caught, for example `{ "modifiers": ["ctrl", "alt"], "key": "d" }` or `{ "modifiers": ["alt"], "key": "f9" }`. If the hotkey is not valid, or is the same as the rewrite hotkey, dictation is switched off for that session (the error is in the log; the rewrite hotkey keeps working). If another app already owns the combination, you get a "Dictation is off" notification.

**Force Persian or English.** Set `"language": "fa"` or `"language": "en"`. Automatic detection is only a guess from the sound of each recording, so force the language if short phrases come out in the wrong one. The value must be a language the model pack knows; otherwise the first dictation shows an error that lists the valid values.

**Add another language pack.** GhostWriter looks for model files in `~/.config/ghostwriter/models/` first and in the models that came with the app second, so you can add packs without rebuilding:
1. Download a pack from [huggingface.co/TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR/tree/main/models) (files in `models/`, for example `fa.tzf.gz`). The files are gzipped; unzip them (`gunzip fa.tzf.gz`).
2. Copy the `.tzf` file into `~/.config/ghostwriter/models/` (create the folder).
3. Set `"model"` to the file name without `.tzf`, and `"language"` to a language that pack contains. Restart.

`silero_vad.onnx` (voice detection) and `tinylid.bin` (language detection for `"auto"`) are looked up the same way. Only `en-fa` and `fa` were tried here; `fa` was checked with one Persian sentence and, being Persian-only, rejects `"language": "en"`. Other packs are untested. Model files are GPL-3.0 (see [License](#-license)).

### Privacy: what stays on your computer

- **Dictation is offline.** Recording, voice detection, language detection and recognition all run on your computer. Dictation makes no network connection, needs no API key and does not use an LLM. This was checked on a packaged build (system call trace: Unix sockets only, no internet sockets).
- Audio is kept in memory only while you hold the key. It is never written to disk. Logs contain durations and character counts, not what you said.
- Only the models are downloaded, once, when you build from source (`npm run fetch-models`). The installers contain them.
- **The rewrite hotkey is a different matter.** It still sends your selected text to the online provider you configured (OpenRouter, Google Gemini, OpenCode Zen), and it needs an internet connection and an API key. Dictation never does that, and dictated text is not sent anywhere unless you then select it and press the rewrite hotkey.
- On Linux the inserted text passes through the clipboard for about half a second.

### Troubleshooting dictation

- **Nothing happens when I hold the keys.** Check `"enabled": true`, that the JSON is valid, and that you restarted. Run GhostWriter from a terminal: the log shows `Dictation hotkey registered` or the reason it is off.
- **"Dictation is off: could not register ctrl+space (another app already uses it)".** Something else owns the shortcut. `Ctrl+Space` often switches the input source on macOS and in some IBus setups on Linux. Turn that shortcut off there, or pick another `dictation.hotkey` (for example `ctrl+alt+space` or `alt+f9`) and restart.
- **Error `config.json: invalid JSON syntax at line…`.** GhostWriter runs on defaults for that session and does not touch your file. Fix the file and restart.
- **No microphone, permission denied, microphone disconnected.** Connect a microphone and make it the default input in the system sound settings. On macOS allow GhostWriter in System Settings → Privacy & Security → Microphone. Then try again; no restart is needed.
- **"Dictation model file … not found".** The model named in `model` is missing from `~/.config/ghostwriter/models/` and from the app's bundled models. A build from source needs `npm run fetch-models` before building.
- **"Dictated text not inserted … It is on the clipboard".** Paste it by hand. This also happens if Ctrl, Shift, Alt or Super are still held 5 seconds after the main key.
- **Wayland.** Not supported: global hotkeys and inserted keystrokes depend on X11. Log in with an "X11" / "Xorg" session.
- **macOS and Windows.** Untested. Please report what you find.

## 💡 Usage Examples

### Improving Writing Quality
Highlight a paragraph in your document and press your hotkey to instantly:
- Fix grammar and spelling
- Improve sentence structure
- Enhance vocabulary while maintaining your voice

### Code Documentation
Select technical comments in your IDE and transform them to:
- Be more clear and concise
- Follow documentation standards
- Explain complex logic in simple terms

### Communication Enhancement
Before sending a message in any chat app:
- Make your tone more professional or friendly
- Ensure your message is clear and concise
- Translate to another language while preserving meaning

## ⚙️ Configuration

On first launch, GhostWriter will ask for:

| Setting | Description | Default |
|---------|-------------|---------|
| **API Key (encrypted)** | Your encrypted API key (set automatically from raw key) | Empty |
| **API Key (raw)** | Plain-text API key — auto-encrypted on next launch | None |
| **Provider** | AI provider: `"openrouter"` or `"google"` | `"openrouter"` |
| **Instruction File** | Path to your `.md` prompt file | `~/ghost-instructions.md` |
| **Model** | Preferred AI model | `openai/gpt-4o-mini` |
| **Hotkey** | Keyboard shortcut | `Cmd/Ctrl + Shift + R` |
| **API Base URL** | Custom API endpoint for OpenAI-compatible providers | OpenRouter default |
| **Proxy URL** | Optional proxy for API calls | None |
| **Dictation** | Offline speech to text, a block of its own: `enabled`, `hotkey`, `model`, `language` (see [Dictation](#dictation-offline-speech-to-text)) | Off |

### Configuration File Template

Create the config file in the appropriate location for your OS:

<details>
<summary><b>Linux</b> — <code>~/.config/ghostwriter/config.json</code></summary>

```json
{
  "api_key_encrypted": "",
  "api_key": null,
  "provider": "openrouter",
  "model": "openai/gpt-4o-mini",
  "instruction_file": "$HOME/.config/ghostwriter/instructions/default.md",
  "hotkey": {
    "modifiers": ["ctrl", "shift"],
    "key": "r"
  },
  "proxy_url": null,
  "api_base_url": null,
  "first_run": false
}
```
</details>

<details>
<summary><b>Windows</b> — <code>%APPDATA%\ghostwriter\config.json</code></summary>

```json
{
  "api_key_encrypted": "",
  "api_key": null,
  "model": "openai/gpt-4o-mini",
  "provider": "openrouter",
  "model": "openai/gpt-4o-mini",
  "instruction_file": "%APPDATA%\\ghostwriter\\instructions\\default.md",
  "hotkey": {
    "modifiers": ["ctrl", "shift"],
    "key": "r"
  },
  "proxy_url": null,
  "api_base_url": null,
  "first_run": true
}
```
</details>

<details>
<summary><b>macOS</b> — <code>~/.config/ghostwriter/config.json</code></summary>

```json
{
  "api_key_encrypted": "",
  "api_key": null,
  "provider": "openrouter",
  "model": "openai/gpt-4o-mini",
  "instruction_file": "$HOME/.config/ghostwriter/instructions/default.md",
  "hotkey": {
    "modifiers": ["cmd", "shift"],
    "key": "r"
  },
  "proxy_url": null,
  "api_base_url": null,
  "first_run": false
}
```
</details>

## 📦 Building from Source

<details>
<summary>Click to expand build instructions</summary>

### Prerequisites
- [Rust](https://rustup.rs) (latest stable)
- [Node.js](https://nodejs.org) (v18+; the model script uses its built-in `fetch`)
- Platform-specific dependencies (see [Tauri docs](https://v2.tauri.app/start/prerequisites/))
- On Linux, the packages CI installs (Debian/Ubuntu names): `libwebkit2gtk-4.1-dev build-essential curl wget file libasound2-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`. `libasound2-dev` is for the microphone. Add `pkg-config` if your system lacks it.

### Build
```bash
git clone https://github.com/arvinmoj/GhostWriter.git
cd GhostWriter
npm ci
npm run fetch-models   # needed before ANY cargo or tauri command
npm run build          # builds dist/, which Tauri needs too
npm run tauri build
```

`npm run fetch-models` downloads the three dictation model files (about 40 MB unpacked: `en-fa.tzf`, `silero_vad.onnx`, `tinylid.bin`) from a pinned Hugging Face revision into `src-tauri/models/`, checks their SHA-256 sums and unpacks them. It skips files that are already there. Without them the Tauri build stops, because it bundles them as resources. Behind a proxy, Node 24+ needs `NODE_USE_ENV_PROXY=1`. The models are never committed (`src-tauri/models/` is git-ignored), and the compiled app never downloads anything for dictation.

The compiled binary will be in `src-tauri/target/release/`, the installers in `src-tauri/target/release/bundle/`.

To check your work, run in `src-tauri/`: `cargo fmt -- --check`, `cargo check`, `cargo clippy -- -D warnings`, `cargo test`; and `npm run test:scripts` in the repo root. Tests that use real speech skip themselves, with a message, when the models are missing. Some tests press keys and overwrite the clipboard, so run them in a session you are not working in.

### Build without dictation (MIT terms only)
```bash
npm run tauri build -- --config '{"bundle":{"resources":null}}' -- --no-default-features
```
This leaves out TinyASR, the speech libraries and the models, so `fetch-models` is not needed. See [License](#-license).

### Development
```bash
npm run fetch-models
npm run build
npm run tauri dev
```

</details>

## 🤝 Contributing

Contributions are welcome! Whether it's:
- 🐛 Bug reports
- 💡 Feature suggestions
- 📝 Documentation improvements
- 🔧 Code contributions

We welcome contributions from everyone. Please read our [Contributing Guide](CONTRIBUTING.md) for details on our code of conduct and the process for submitting pull requests.

## 📄 License

GhostWriter's own source code is [MIT](LICENSE) — (c) Arvin.

**Builds with dictation are GPL-3.0.** Dictation (on by default in builds) links [TinyASR](https://github.com/dkaraush/tinyasr), which is GPL-3.0-or-later, and ships its GPL-3.0 models. Binaries and installers built that way, as a whole, are distributed under the terms of the GNU GPL version 3 or later, with no warranty, and whoever passes them on must also provide the corresponding source. Releases from v1.1.0 on attach it as `GhostWriter_<version>_source.tar.gz`. The full text is in `src-tauri/licenses/GPL-3.0.txt` (and next to the licences in an installed package); credits for TinyASR, its models, Silero VAD and the training data are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). The `LICENSE` file is unchanged. To get a build under MIT terms only, build without dictation (see [Building from Source](#-building-from-source)).

## 🙏 Acknowledgments

- [Rust](https://www.rust-lang.org) — For performance and safety
- [Tauri](https://tauri.app) — For the amazing cross-platform framework
- [OpenRouter](https://openrouter.ai) — For unified AI model access
- [Google Gemini](https://ai.google.dev) — For direct Gemini API access
- [OpenCode Zen](https://opencode.ai/docs/zen/) — For free AI model access (Big Pickle)

---

<div align="center">

**⭐ If GhostWriter saves you time, consider starring the repo!**

[Report Bug](https://github.com/arvinmoj/GhostWriter/issues) · [Request Feature](https://github.com/arvinmoj/GhostWriter/issues) · [Download](https://github.com/arvinmoj/GhostWriter/releases)

</div>