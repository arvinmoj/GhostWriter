# GhostWriter - Help & Usage Guide

## Getting Started

GhostWriter is a system-wide AI text refiner that works in any application. Once configured, simply select text and press your hotkey to transform it using AI.

## Step 1: Get an API Key

GhostWriter supports multiple AI providers. Choose the one that fits your needs:

### Option A: OpenCode Zen (Free models available)
1. Visit [https://opencode.ai/zen](https://opencode.ai/zen)
2. Sign up and create an API key
3. Recommended free model: **Big Pickle** (`big-pickle`), 200K context
4. Set `api_base_url` to `https://opencode.ai/zen/v1/chat/completions` in your config

### Option B: OpenRouter (200+ models, pay-per-use)
1. Visit [https://openrouter.ai](https://openrouter.ai)
2. Sign up for a free account
3. Navigate to **Account → API Keys**
4. Create a new API key (it will start with `sk-or-...`)
5. Copy the key - you'll need it for the next step

### Option C: Google Gemini Direct (free tier available)
1. Visit [https://aistudio.google.com/apikey](https://aistudio.google.com/apikey)
2. Create a free API key
3. Set `provider: "google"` and `model: "gemini-2.5-flash"` in your config
4. No `api_base_url` needed — connects directly to Google's API

## Step 2: Configure GhostWriter

Create the config file in the appropriate location for your operating system:

#### macOS
```bash
mkdir -p ~/.config/ghostwriter
cat > ~/.config/ghostwriter/config.json << EOF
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
EOF
```

#### Linux
```bash
mkdir -p ~/.config/ghostwriter
cat > ~/.config/ghostwriter/config.json << EOF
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
EOF
```

#### Windows (PowerShell)
```powershell
$configDir = "$env:APPDATA\ghostwriter"
New-Item -ItemType Directory -Force -Path $configDir
@"
{
  "api_key_encrypted": "",
  "api_key": null,
  "provider": "openrouter",
  "model": "openai/gpt-4o-mini",
  "instruction_file": "$env:APPDATA\ghostwriter\instructions\default.md",
  "hotkey": {
    "modifiers": ["ctrl"],
    "key": "r"
  },
  "proxy_url": null,
  "api_base_url": null,
  "first_run": true
}
"@ | Set-Content -Path "$configDir\config.json" -Encoding UTF8
```

Then restart GhostWriter. You can set `"api_key"` to your raw key in the config file — GhostWriter will auto-encrypt it and clear the plain-text field on next startup.

## Step 3: Create Instruction Files

Instruction files tell GhostWriter how to process your text. They're simple Markdown files stored in the instructions directory within your config folder.

### Default Instruction File
GhostWriter automatically creates the default instruction file in your config directory:
- **macOS**: `~/.config/ghostwriter/instructions/default.md`
- **Linux**: `~/.config/ghostwriter/instructions/default.md`
- **Windows**: `%APPDATA%\ghostwriter\instructions\default.md`

With content:
```
You are a helpful AI assistant. Improve the user's text for clarity, grammar, and style while preserving the original meaning and tone. Focus on making the text more professional and polished without adding unnecessary information.
```

### Custom Instruction Examples

**Grammar Fix (`grammar.md`):**
```
You are a professional editor. Correct all grammar, spelling, and punctuation errors.
Preserve the original tone and style. Do not add or remove information.
```

**Translation to French (`translate_french.md`):**
```
Translate the following text to French.
Keep technical terms and proper nouns in their original English form.
Maintain the original tone and formatting.
```

**Friendly Tone (`friendly.md`):**
```
Rewrite the following text in a warm, friendly, and conversational tone.
Make it feel natural and approachable while preserving the core message.
```

**Code Review (`code_review.md`):**
```
You are a senior software engineer. Review the code for:
- Bugs and logic errors
- Performance issues
- Security vulnerabilities
- Code style and best practices
Provide specific, actionable suggestions for improvement.
```

**Concise Summary (`concise.md`):**
```
Shorten the following text to half its length without losing essential information.
Be direct and concise. Remove filler words and redundant phrases.
```

To use a custom instruction file, update your config with the appropriate path for your OS:
```json
{
  "instruction_file": "/path/to/your/instructions/grammar.md"
}
```
Examples:
- **macOS**: `"$HOME/.config/ghostwriter/instructions/grammar.md"`
- **Linux**: `"/home/yourname/.config/ghostwriter/instructions/grammar.md"`
- **Windows**: `"%APPDATA%\\ghostwriter\\instructions\\grammar.md"`

## Step 4: Using the Hotkey

### Default Hotkey
- **macOS**: `Cmd + Shift + R`
- **Windows/Linux**: `Ctrl + Shift + R`

### Usage Flow
1. Select text in any application (Notes, Word, Slack, IDE, browser, etc.)
2. Press the hotkey
3. GhostWriter will:
   - Try `Cmd+C`/`Ctrl+C` to copy any existing selection
   - If nothing is selected, fall back to `Cmd+A`/`Ctrl+A` (Select All) then `Cmd+C`/`Ctrl+C`
   - Send your text + instruction to the configured AI provider
   - Wait for the AI response
   - Simulate `Cmd+V`/`Ctrl+V` (Paste) to replace original text
4. The transformed text appears instantly!

### Hotkey Customization
To change the hotkey, edit your config file:
```json
{
  "hotkey": {
    "modifiers": ["cmd", "option"],
    "key": "t"
  }
}
```
Valid modifier keys: `cmd` (or `super`), `ctrl`, `alt`, `option`, `shift`
Valid key: a letter or number (a-z, 0-9), `space`, `f1` to `f24`, `enter`, `tab` and similar named keys
The same format is used for the dictation hotkey (see Step 5).

## Step 5: Dictation (offline speech to text, optional)

Hold a hotkey, speak, release, and the text appears at the cursor. It runs on your computer (English and Persian), needs no API key and is **off until you enable it**.

> Tested on Linux with X11 only, and not yet with a real microphone. **Wayland is not supported.** macOS and Windows are **untested**.

### Turn it on
1. Start GhostWriter once so that `config.json` exists (`~/.config/ghostwriter/config.json`; on Windows `C:\Users\you\.config\ghostwriter\config.json`).
2. Add this block to the JSON, with a comma after the entry before it:
```json
"dictation": {
  "enabled": true,
  "hotkey": { "modifiers": ["ctrl"], "key": "space" },
  "model": "en-fa",
  "language": "auto"
}
```
For example, a whole file:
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
3. Quit GhostWriter from the tray menu and start it again. Dictation settings are read only at start-up.
4. Put the cursor in a text field, **hold `Ctrl+Space`, speak, release.** The tray icon shows a red dot while the microphone is on.

### Settings
Everything is optional; missing fields take the default shown.

| Field | Default | Meaning |
|-------|---------|---------|
| `enabled` | `false` | Turns dictation on |
| `hotkey` | `ctrl` + `space` | Same format as the rewrite hotkey. Must differ from it, or dictation is switched off for the session |
| `model` | `"en-fa"` | Model pack: the file `<model>.tzf` |
| `language` | `"auto"` | `"auto"`, or force `"en"` or `"fa"` |

- **Change the hotkey:** edit `dictation.hotkey`, e.g. `{ "modifiers": ["alt"], "key": "f9" }`, and restart.
- **Force Persian or English:** `"language": "fa"` or `"en"`. Do this if automatic detection picks the wrong language for short phrases.
- **Add another language pack:** download a pack from https://huggingface.co/TelegramMessenger/TinyASR/tree/main/models, unzip it (`gunzip fa.tzf.gz`), put the `.tzf` file in `~/.config/ghostwriter/models/`, set `"model"` to its name without `.tzf` and `"language"` to a language it contains, and restart. Files in that folder win over the ones bundled with the app. Only `en-fa` and `fa` were tried; other packs are untested.

### Good to know
- The whole recording is transcribed after you release; there is no live text.
- Silence and taps under half a second insert nothing. A recording ends by itself after 5 minutes.
- The system's default microphone is used.
- Text is inserted only after you let go of Ctrl, Shift, Alt and Super. On Linux it goes in through the clipboard (Shift+Insert) and your clipboard is put back; if inserting fails, the text stays on the clipboard.
- Dictation uses no network and no API key. The rewrite hotkey still sends your text to the online provider you configured.
- Licence: builds with dictation are distributed under GPL-3.0 (see README, License, and `THIRD-PARTY-NOTICES.md`).

### Dictation troubleshooting
- **Nothing happens:** check `"enabled": true`, valid JSON, and that you restarted. Run GhostWriter from a terminal to read the log.
- **"Dictation is off: could not register …":** another app owns the shortcut. `Ctrl+Space` often switches the input source on macOS and in some IBus setups on Linux. Free that shortcut or choose another `dictation.hotkey` and restart.
- **"config.json: invalid JSON syntax":** GhostWriter ran on defaults and left your file alone. Fix it and restart.
- **Microphone errors (not found, permission denied, disconnected):** connect a microphone and make it the default input. On macOS allow GhostWriter under Privacy & Security → Microphone. No restart needed.
- **"Dictation model file … not found":** put the model in `~/.config/ghostwriter/models/` or, if you build from source, run `npm run fetch-models` and rebuild.
- **Wayland:** not supported. Use an X11 session.
- **macOS and Windows:** untested.

## Troubleshooting

### App quit unexpectedly on macOS
This usually means missing accessibility permissions:
1. Go to **System Settings → Privacy & Security → Accessibility**
2. Find GhostWriter in the list and enable it
3. You may also need to enable **Input Monitoring**
4. Restart GhostWriter

### No text transformation happening
Check these:
1. Is GhostWriter running? (Look for the icon in your menu bar)
2. Did you press the correct hotkey?
3. Is text actually selected when you press the hotkey?
4. Do you have an internet connection? (Required for API calls)
5. Check the app logs: Run GhostWriter from Terminal to see output

### API Key Issues
- Verify your API key is correct for the provider you're using
- Check you have credits/balance in your provider account
- If using a custom `api_base_url`, make sure it's set correctly (e.g., `https://opencode.ai/zen/v1/chat/completions`)
- The key is stored encrypted in your config file:
  - **macOS**: `~/.config/ghostwriter/config.json`
  - **Linux**: `~/.config/ghostwriter/config.json`
  - **Windows**: `%APPDATA%\ghostwriter\config.json`
- To reset: delete the config file and restart the app
- **Auto-encryption**: You can set `"api_key"` to your raw key in the config file — GhostWriter will encrypt it on startup and clear the plain-text field automatically

### Performance
- First request may be slower (API initialization)
- Subsequent requests are faster
- Typical response time: 1-3 seconds depending on model and text length

## Privacy & Security

- **Your API key stays local**: Encrypted and stored only on your machine
- **No data collection**: GhostWriter doesn't track usage or collect analytics
- **Provider choice**: Text is sent to the API provider you configure (OpenRouter, Google Gemini, or OpenCode Zen)
- **No logging**: Your text and API key are never logged or stored beyond memory
- **Dictation is offline**: speech recognition runs on your computer. Audio stays in memory while you hold the key and is never saved; nothing is sent anywhere. This applies to dictation only, the rewrite hotkey above still calls an online provider
- **Open source**: Inspect the code at https://github.com/arvinmoj/GhostWriter

> **Note**: Big Pickle's free tier on OpenCode Zen may use data for model improvement. Use OpenRouter or paid Zen models if this is a concern.

## File Locations

### Configuration
- **Config file**:
  - macOS: `~/.config/ghostwriter/config.json`
  - Linux: `~/.config/ghostwriter/config.json`
  - Windows: `%APPDATA%\ghostwriter\config.json`
- **Instructions directory**:
  - macOS: `~/.config/ghostwriter/instructions/`
  - Linux: `~/.config/ghostwriter/instructions/`
  - Windows: `%APPDATA%\ghostwriter\instructions\`
- **Dictation models** (optional, your own packs): `~/.config/ghostwriter/models/` (Windows: `%USERPROFILE%\.config\ghostwriter\models\`)
- **Default instruction**:
  - macOS: `~/.config/ghostwriter/instructions/default.md`
  - Linux: `~/.config/ghostwriter/instructions/default.md`
  - Windows: `%APPDATA%\ghostwriter\instructions\default.md`

### Application
- **Binary**: `/Applications/GhostWriter.app/Contents/MacOS/ghostwriter` (if installed via DMG)
- **Logs**: Run from Terminal to see real-time output
- **Config file location**:
  - macOS: `~/.config/ghostwriter/`
  - Linux: `~/.config/ghostwriter/`
  - Windows: `%APPDATA%\ghostwriter\`

## Advanced Usage

### Reloading Configuration
GhostWriter does **not** watch for file changes automatically. After editing the config file or switching instruction files, restart GhostWriter for the changes to take effect.

### Multiple Instruction Files
Create multiple `.md` files and switch between them by updating the `instruction_file` path in your config.

### Custom Models
Change the model in your config:
```json
{
  "model": "big-pickle"
}
```
For OpenCode Zen (set `api_base_url` to `https://opencode.ai/zen/v1/chat/completions`):
- `big-pickle` — **Free**, 200K context, excellent coding agent
- `deepseek-v4-flash-free` — Free model
- `mimo-v2.5-free` — Free model
- `nemotron-3-ultra-free` — Free model

For Google Gemini (set `provider: "google"`, no `api_base_url` needed):
- `gemini-2.5-flash` — Fast, free tier (10-15 RPM)
- `gemini-2.5-pro` — Most capable Google model
- `gemini-2.0-flash-lite` — Ultra-cheap (deprecated, may return 429)

For OpenRouter (no `api_base_url` needed — uses default):
- `openai/gpt-4o` (most capable)
- `openai/gpt-4o-mini` (fast & cheap, default)
- `anthropic/claude-sonnet-4` (excellent for writing)
- `meta-llama/llama-3.1-70b-instruct` (open source option)

### Custom API Base URL
GhostWriter can connect to any OpenAI-compatible API endpoint. Set `api_base_url` in your config to override the default OpenRouter URL:

```json
{
  "api_base_url": "https://opencode.ai/zen/v1/chat/completions"
}
```

This enables using providers like OpenCode Zen with free models. Leave as `null` or omit to use the default OpenRouter endpoint.

### Proxy Configuration
GhostWriter can route API requests (to any provider) through an HTTP or SOCKS proxy. Set the `proxy_url` field in your config:
```json
{
  "proxy_url": "http://127.0.0.1:8080"
}
```
Supported protocols:
- `http://` - HTTP proxy
- `https://` - HTTPS proxy
- `socks5://` - SOCKS5 proxy

Omit or set to `null` to connect directly without a proxy.

## Frequently Asked Questions

**Q: Does GhostWriter work offline?**
A: The rewrite hotkey does not: it needs an internet connection to reach the configured AI provider's API. Dictation (Step 5) does work offline.

**Q: Is there a usage cost?**
A: It depends on your provider. OpenRouter charges per-token based on the model. Google Gemini has a free tier with rate limits (~10-15 RPM). OpenCode Zen has free models (Big Pickle, DeepSeek V4 Flash Free) as well as paid options.

**Q: Can I use local models instead?**
A: Not for rewriting in this version - it requires an API connection to OpenRouter, Google Gemini, or OpenCode Zen. (Offline speech to text, Step 5, is separate.)

**Q: What's Big Pickle?**
A: Big Pickle is a free AI model available through OpenCode Zen. It has a 200K context window and is optimized for coding tasks. It's free for a limited time while the OpenCode team collects feedback.

**Q: What happens if I select a lot of text?**
A: There's a practical limit based on the model's context window (typically 8K-32K tokens). Very large selections may be truncated.

**Q: Does it work in password fields or secure inputs?**
A: No, for security reasons it cannot access text in secure input fields.

**Q: How do I quit GhostWriter?**
A: Right-click the menu bar icon and select "Quit", or run `pkill -f ghostwriter` in Terminal.

## Getting Help

If you encounter issues:
1. Check the troubleshooting section above
2. Run GhostWriter from Terminal to see error output
3. Visit the GitHub repository: https://github.com/arvinmoj/GhostWriter
4. Ensure you have the latest version

Happy writing!