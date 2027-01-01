# GhostWriter Help

## Open Settings

Launch GhostWriter and choose **Settings…** from the tray or menu bar icon. If the panel is already open, the menu item brings it to the front. Closing the panel leaves GhostWriter and its shortcuts running. To stop the app, choose **Quit** from the tray.

Click **Save settings** to apply profile changes, the active profile, shortcuts, dictation settings, and the proxy. The panel warns before closing with unsaved edits; choosing **Quit** from the tray exits at once and discards them. If a save is rejected, correct the reported fields and save again; it doesn't replace the saved configuration. Changes saved from the panel don't require a restart. API key and instruction actions have their own buttons and apply separately.

## Providers and API keys

1. Get an API key from your provider, such as [OpenRouter](https://openrouter.ai/), [Google AI Studio](https://aistudio.google.com/apikey), or [OpenCode Zen](https://opencode.ai/zen).
2. In **Providers**, click **Add profile**. Give it a **Name**, select a **Provider type**, and enter the **Model** ID from your provider's catalog.
   - **OpenRouter:** choose **OpenRouter / OpenAI-compatible** and leave **Base URL** blank. An example model ID is `openai/gpt-4o-mini`.
   - **Google Gemini:** choose **Google Gemini** and enter a Gemini model ID, for example `gemini-2.5-flash`. Google ignores **Base URL**.
   - **Other OpenAI-compatible services:** choose **OpenRouter / OpenAI-compatible** and enter the full chat-completions URL, not just the host or `/v1`. For OpenCode Zen, use `https://opencode.ai/zen/v1/chat/completions` with a model your account can access.
3. Click **Use for rewriting**, then **Save settings** to save and activate the profile. For a profile you want to keep but not use yet, skip **Use for rewriting**. Selecting a profile in the dropdown only opens it for editing.
4. Enter the key in **API key** and click **Save key**. A new profile must be saved before its key can be saved. The field clears after saving and shows **Key saved** without revealing the stored value. Blank keeps the existing key; **Remove key** clears it after confirmation.
5. Click **Test connection** to send one request with fixed sample text and a fixed instruction, not your document or selected prompt. It uses the current provider fields and proxy, and the entered key if present or the saved key otherwise. Testing does not save settings or switch the active profile. Your provider's usage limits and pricing still apply.

To switch providers, pick the profile, click **Use for rewriting**, then **Save settings**. To remove a profile and its key, choose **Delete profile** and save; at least one profile must remain.

## Rewrite: instructions and shortcut

Instructions are Markdown files. The app creates `instructions/default.md` in its config folder. You can use it as-is or write something like:

```markdown
Fix grammar, spelling, and punctuation. Preserve my meaning and tone.
```

- Pick a file under **Instruction files** to open it. Edit **Instruction text (Markdown)** and click **Save instruction** to write the text. Click **Use for rewriting** to make that file the active instruction. Opening it for editing alone doesn't change the active instruction.
- To make a new prompt, type a plain file name such as `translate.md` under **Name for new or renamed file**, click **Create file**, then edit and save its text. For example: “Translate to French. Preserve proper names and formatting.”
- **Rename file** and **Delete file** manage files inside the instructions folder. You can't delete the active file; switch to another instruction first. `default.md` can't be renamed or deleted in the panel; **Reset default** restores its built-in text. A file outside the folder that's already selected in `config.json` can be edited in the panel, but the panel doesn't browse for external files.

The default rewrite shortcut is **Cmd+R** on macOS and **Ctrl+R** on Windows and Linux. Select text in an editable field and use the shortcut. GhostWriter copies the selection, sends the text and instruction to the active provider, and pastes the response. If the clipboard is empty or unchanged after copying, GhostWriter tries Select All and Copy. Only use the shortcut where you're comfortable sending the text to your provider.

To change either shortcut, open **Rewrite** or **Dictation**, click **Record shortcut**, press the combination, then click **Save settings**. GhostWriter suspends its shortcuts while recording the combination. Press **Esc** or click **Cancel recording** to cancel. Choose different combinations for rewrite and enabled dictation. If a new shortcut can't be registered, the panel reports the problem instead of saving it.

## Offline dictation

1. Open **Dictation** and check **Enable offline dictation**. Dictation is off by default. If the page says dictation isn't included, your build doesn't have the feature.
2. Pick a language from the list (see below). **English** and **Persian** are included.
3. Click **Save settings** if you enabled dictation in step 1. Focus the text field where you want the result, hold **Ctrl+Space** (the default), speak, then release. The tray icon shows a red dot while the microphone is on.

### Choose a language

- Search by English name, the language's own name or its code. With the keyboard, press **Down** from the search box to reach the results and **Enter** to choose.
- Each language shows **In use**, **Ready** (already installed) or its download size. Packs are about 30 to 40 MB and come from [TinyASR on Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR). One pack can cover several languages, so others may become **Ready** too.
- Clicking a language does the rest: download, check, install and select. It takes effect at once, without **Save settings**, and leaves your other unsaved edits alone. It doesn't switch dictation on; use **Turn on dictation** for that.
- One download runs at a time. You can **Cancel** or **Retry** it. Closing Settings doesn't stop it; quitting GhostWriter does, and the next try starts over. If you choose another language meanwhile, the download is kept but doesn't replace your choice.
- **Use Automatic** detects the language among those of the current pack only, which the page lists.
- Recognition is offline. Only the download needs the internet, and nothing about you, your audio or your text is sent. It uses the **Proxy URL** if set, otherwise the system proxy.
- Downloaded packs are stored in the `models` folder inside the config folder. Under **Packs you downloaded or added**, **Remove** deletes a downloaded pack that isn't in use.

If a download fails, the page says why. Check your connection, the proxy setting and free disk space, then click **Retry**. The language you were using keeps working.

### Advanced: add a pack by hand

You don't need this for listed languages. To use a compatible `.tzf` pack of your own, put it in the `models` folder (**Advanced → Open config folder**, create `models` if needed), then reopen Settings and choose one of its languages under **Packs you downloaded or added**. A `.tzf.gz` file must be decompressed first. A file there takes precedence over a bundled pack of the same name. The app looks for `silero_vad.onnx` (voice activity detection) and `tinylid.bin` (for Automatic) in the same order.

### What to expect

- Speech is transcribed after you release the shortcut. Silence and recordings under half a second insert nothing. A recording stops after five minutes. GhostWriter uses the system's default microphone.
- Let go of the modifiers after releasing the main key. GhostWriter waits up to five seconds for Ctrl, Shift, Alt, and Super to be released before inserting. On Linux, it uses Shift+Insert and restores the clipboard and primary selection after a successful insert. If a notification says your text is still on the clipboard, paste it manually.
- Rewrite and dictation don't run at the same time. Dictation doesn't use an API key, and recognition doesn't use the network; only a language download does. Audio stays in memory during capture and recognition and is not saved to disk. Rewriting dictated text is a separate action that sends the text to the configured endpoint.
- Dictation has been tested on Linux/X11. macOS and Windows dictation have not been verified. Wayland is not supported. See [the README license section](README.md#license) for distribution terms.

## Advanced: config.json reference

**Advanced** shows the app version and config path. **Open config folder** opens `~/.config/ghostwriter/` on macOS and Linux, or `%USERPROFILE%\.config\ghostwriter\` on Windows. The folder contains `config.json`, the `instructions/` directory, and the `models/` directory for downloaded or hand-added packs. Use **Proxy URL** to set an optional HTTP, HTTPS, or SOCKS5 proxy for API calls, connection tests and language downloads. Leave it blank for no explicit proxy.

Use the panel for live changes. GhostWriter doesn't watch the file for manual edits: rewriting reads `config.json` on each press, but manually editing it doesn't re-register shortcuts or reconfigure running dictation. For hand edits to those settings, quit before editing and relaunch afterward, or use the panel instead. To see edits in the panel, close and reopen it. If the file can't be parsed, Settings refuses to overwrite it. Fix the file outside the app, then click **Reload** in the panel to resume editing.

### Provider profiles and precedence

| Field | Meaning |
| --- | --- |
| `profiles` | Array of profiles, each with a unique string `id`, display `name`, `provider`, `model`, optional `api_base_url`, and its own `api_key_encrypted`. The panel manages IDs. |
| `active_profile` | The ID of the profile in use for rewriting. |
| `provider` | Top-level provider used for rewrite: `openrouter` (default; also used for OpenAI-compatible endpoints) or `google`. |
| `model` | Top-level model ID used for rewrite. The default is `openai/gpt-4o-mini`. |
| `api_base_url` | Top-level full chat-completions URL for `openrouter` profiles. `null` uses OpenRouter's default endpoint; Google ignores it. |
| `api_key_encrypted` | Top-level stored key for rewrite; the matching field on each profile holds that profile's key. Leave these fields to the app. |
| `api_key` | Legacy plaintext input at the top level, normally `null`. Startup converts a non-empty legacy key into the stored form and clears the plaintext field if the save succeeds. Prefer **Save key**. |

An older file without `profiles` or `active_profile` loads as a single **Default** profile. Saving through the panel mirrors the active profile's `provider`, `model`, `api_base_url`, and `api_key_encrypted` to the top level. **On load, the top-level values win.** If the current active profile already matches those four values, it stays active. Otherwise GhostWriter prefers an existing profile that matches. If none matches, it updates the profile addressed by `active_profile`, or creates a **Default** profile when that ID is missing or unknown. Editing only `active_profile` isn't enough to switch providers; use the panel or keep the four top-level values in sync.

The name `api_key_encrypted` is historical. The stored form is **obfuscation, not secure encryption**. It is tied to the machine's hostname; after changing hostnames or moving your config to another computer, you may need to enter keys again. Keep config files and backups private. The panel only shows whether a key exists and never displays the saved value.

### Other fields

| Field | Meaning |
| --- | --- |
| `instruction_file` | Path to the Markdown prompt. The default is `instructions/default.md` inside the config folder. Use a literal full path; GhostWriter does not expand `~`, `$HOME`, or `%USERPROFILE%` in JSON. |
| `hotkey` | Rewrite shortcut object with `modifiers` and `key`. Default: `cmd` + `r` on macOS, `ctrl` + `r` elsewhere. |
| `proxy_url` | Optional API proxy URL (`http://`, `https://`, or `socks5://`), or `null`. |
| `first_run` | App-managed flag; leave it alone. |
| `dictation` | Optional object; defaults to off. `enabled` turns it on, `hotkey` defaults to `ctrl` + `space`, `model` is a pack filename without `.tzf` (default `en-fa`), and `language` defaults to `auto`. For a fixed language, use a code supplied by the selected pack, such as `en` or `fa` for `en-fa`. |

Modifier names include `cmd` (or `super`), `ctrl`, `alt` (or `option`), and `shift`. Keys can be letters, digits, or names such as `space`, `enter`, or `f9`. Use at least one modifier to avoid catching ordinary typing.

To enable dictation by hand, replace or add this property inside the existing top-level JSON object, keeping the surrounding commas valid:

```json
"dictation": {
  "enabled": true,
  "hotkey": { "modifiers": ["ctrl"], "key": "space" },
  "model": "en-fa",
  "language": "auto"
}
```

This complete Linux example has one profile, dictation on, and no API key. Replace the example instruction path with yours. Escape backslashes in Windows paths, and use `cmd` for the default rewrite shortcut on macOS. Don't overwrite a working config just to enable dictation.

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

## Troubleshooting

- **Rewrite doesn't run.** Check the shortcut shown in **Rewrite** and the active profile in **Providers**. Use **Test connection** to check the model, key, endpoint, and network or proxy before trying again. A local OpenAI-compatible server is also an option if it accepts the API requests GhostWriter sends; rewrite needs a reachable endpoint, while dictation does not.
- **Rewrite can't copy or paste on macOS.** Check that GhostWriter is allowed under System Settings → Privacy & Security → Accessibility. For microphone access, check Privacy & Security → Microphone.
- **Shortcut is taken.** `Ctrl+Space` may switch the input source on macOS or in some IBus setups. Free the combination in the other app or record another one and click **Save settings**.
- **Dictation doesn't record.** Check that **Enable offline dictation** is saved and you're using the displayed shortcut. Connect a microphone and choose it as the system's default input. Try again after granting any required permissions.
- **Pack isn't listed or can't be loaded.** Verify that the unpacked file ends in `.tzf` and is in the `models` subfolder, then reopen Settings. For source builds with missing bundled models, run `npm run fetch-models` before rebuilding.
- **Nothing works on a Wayland session.** Use an X11/Xorg session instead.

If the problem persists, run GhostWriter from a terminal to see errors and report the issue at [GitHub Issues](https://github.com/arvinmoj/GhostWriter/issues). Don't post your API key or config file.
