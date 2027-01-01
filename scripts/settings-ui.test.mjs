// The page with mocked commands: `npm run test:ui` (Node 22.22.2+, 24.15+, or >=26).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { JSDOM } from "jsdom";
import { createApi, toApiError } from "../src/api.ts";
import { mountSettings } from "../src/page.ts";
import { loadSettings } from "../src/state.ts";

/** An `invoke` that records each call and answers with `answer`. */
function recorder(answer = async () => null) {
  const calls = [];
  const invoke = (cmd, args) => {
    calls.push([cmd, args]);
    return answer(cmd, args);
  };
  return { calls, invoke };
}

test("every command is sent under its documented name and arguments", async () => {
  const { calls, invoke } = recorder();
  const api = createApi(invoke);
  const profile = { id: "p", name: "n", provider: "google", model: "m", api_base_url: null };
  const settings = { profiles: [profile] };

  await api.getSettings();
  await api.saveSettings(settings);
  await api.suspendHotkeys();
  await api.resumeHotkeys();
  await api.setProfileKey("p", "k");
  await api.removeProfileKey("p");
  await api.testConnection(profile, null, null);
  await api.listPacks();
  await api.listPackLanguages("en-fa");
  await api.listLanguages();
  await api.chooseLanguage("fr");
  await api.chooseLanguage("en", "mine");
  await api.downloadStatus();
  await api.cancelDownload();
  await api.removeLanguagePack("fr-de");
  await api.listInstructions();
  await api.readInstruction(null);
  await api.saveInstruction("a.md", "text");
  await api.createInstruction("a", "text");
  await api.renameInstruction("a.md", "b");
  await api.deleteInstruction("b.md");
  await api.selectInstruction("default.md");
  await api.resetDefaultInstruction();

  assert.deepEqual(calls, [
    ["get_settings", undefined],
    ["save_settings", { settings }],
    ["suspend_hotkeys", undefined],
    ["resume_hotkeys", undefined],
    ["set_profile_key", { profile_id: "p", key: "k" }],
    ["remove_profile_key", { profile_id: "p" }],
    ["test_connection", { profile, key: null, proxy_url: null }],
    ["list_packs", undefined],
    ["list_pack_languages", { model: "en-fa" }],
    ["list_languages", undefined],
    ["choose_language", { language: "fr", pack: null }],
    ["choose_language", { language: "en", pack: "mine" }],
    ["download_status", undefined],
    ["cancel_download", undefined],
    ["remove_language_pack", { pack: "fr-de" }],
    ["list_instructions", undefined],
    ["read_instruction", { name: null }],
    ["save_instruction", { name: "a.md", content: "text" }],
    ["create_instruction", { name: "a", content: "text" }],
    ["rename_instruction", { from: "a.md", to: "b" }],
    ["delete_instruction", { name: "b.md" }],
    ["select_instruction", { name: "default.md" }],
    ["reset_default_instruction", undefined],
  ]);
});

test("the backend's error keeps its code and fields", () => {
  const error = { code: "validation", message: "no", fields: [{ field: "a", message: "b" }] };
  assert.deepEqual(toApiError(error), error);
});

test("Tauri's plain-string refusal becomes an internal error with that text", () => {
  assert.deepEqual(toApiError("Command x not allowed by ACL"), {
    code: "internal",
    message: "Command x not allowed by ACL",
    fields: [],
  });
  assert.equal(toApiError(new Error("boom")).message, "boom");
});

const view = { config_error: null, version: "1" };

const fixture = {
  ...view, config_dir: "/test/config", profiles: [{ id: "p", name: "Default", provider: "openrouter", model: "model", api_base_url: null, has_key: true }],
  active_profile: "p", instruction_file: "/test/config/instructions/default.md", proxy_url: null,
  hotkey: { modifiers: ["ctrl"], key: "r" }, dictation_available: true,
  dictation: { enabled: false, hotkey: { modifiers: ["ctrl"], key: "space" }, model: "test", language: "auto" },
};

async function page(t, answer, settings = fixture) {
  const dom = new JSDOM(readFileSync(new URL("../index.html", import.meta.url), "utf8"));
  const win = dom.window;
  // As in the app: the dialog plugin makes confirm() async, so its result is
  // always truthy, and the window has no permission to call it.
  win.confirm = () => Promise.resolve(false);
  win.HTMLDialogElement.prototype.showModal ??= function () { this.open = true; };
  win.HTMLDialogElement.prototype.close ??= function () {
    this.open = false;
    this.dispatchEvent(new win.Event("close"));
  };
  t.after(() => win.close());
  const { calls, invoke } = recorder(async (cmd, args) => {
    if (cmd === "get_settings") return structuredClone(settings);
    if (answer) return answer(cmd, args);
    return null;
  });
  await mountSettings(win, createApi(invoke));
  const el = (id) => win.document.getElementById(id);
  const click = (id) => el(id).click();
  const input = (id, value, event = "input") => {
    el(id).value = value;
    el(id).dispatchEvent(new win.Event(event, { bubbles: true }));
  };
  const flush = () => new Promise((resolve) => setImmediate(resolve));
  const go = (section) => win.document.querySelector(`[data-section=${section}]`).click();
  const reply = async (id) => {
    assert.ok(el("confirm-action")?.open, "It should ask first");
    click(id);
    await flush();
    assert.ok(!el("confirm-action").open);
  };
  const accept = () => reply("confirm-yes");
  const decline = () => reply("confirm-no");
  return { win, el, click, accept, decline, input, flush, go, calls };
}

test("Advanced saves a corrected proxy without losing the rejected draft", async (t) => {
  const ui = await page(t, (cmd, args) => {
    if (cmd !== "save_settings") return null;
    if (args.settings.proxy_url === "invalid") throw { code: "validation", message: "Check the settings", fields: [{ field: "proxy_url", message: "Use an HTTP or SOCKS5 URL" }] };
    return { ...fixture, ...args.settings };
  });
  ui.go("advanced");
  assert.ok(ui.el("proxy-url"), "Advanced should provide a proxy field");
  assert.equal(ui.el("app-version").textContent, fixture.version);
  ui.input("proxy-url", "invalid");
  assert.match(ui.el("save-status").textContent, /unsaved/i);
  ui.click("save-settings");
  await ui.flush();
  assert.equal(ui.el("proxy-url").value, "invalid");
  assert.equal(ui.el("proxy-url").getAttribute("aria-invalid"), "true");
  ui.input("proxy-url", "socks5://127.0.0.1:8000");
  ui.click("save-settings");
  await ui.flush();
  assert.match(ui.el("save-status").textContent, /saved/i);
  assert.doesNotMatch(ui.el("save-status").textContent, /unsaved/i);
  ui.click("open-config-folder");
  await ui.flush();
  assert.deepEqual(ui.calls.at(-1), ["open_config_folder", undefined]);
});

test("Providers adds, activates and saves a profile before saving its write-only key", async (t) => {
  let persisted = structuredClone(fixture);
  const ui = await page(t, (cmd, args) => {
    if (cmd === "save_settings") {
      const { settings } = args;
      const newIndex = settings.profiles.findIndex(({ id }) => id.startsWith("new-"));
      const profiles = settings.profiles.map((profile, i) => ({ ...profile, id: i === newIndex ? "p2" : profile.id }));
      return (persisted = { ...fixture, ...settings, profiles, active_profile: newIndex < 0 ? settings.active_profile : "p2" });
    }
    if (cmd === "set_profile_key" || cmd === "remove_profile_key") {
      return { ...persisted, profiles: persisted.profiles.map((p) => p.id === args.profile_id ? { ...p, has_key: cmd === "set_profile_key" } : p) };
    }
    return null;
  });
  assert.ok(ui.el("add-profile"), "Providers should offer Add profile");
  assert.equal(ui.el("profile-key").value, "");
  ui.click("add-profile");
  ui.input("profile-name", "Local service");
  ui.input("profile-model", "new-model");
  ui.input("profile-base-url", "http://127.0.0.1:8000/chat");
  ui.input("profile-key", "fixture-only");
  ui.click("activate-profile");
  ui.click("test-connection");
  await ui.flush();
  assert.equal(ui.calls.at(-1)[0], "test_connection");
  assert.equal(ui.calls.at(-1)[1].profile.model, "new-model");
  ui.click("save-settings");
  await ui.flush();
  const settings = ui.calls.find(([cmd]) => cmd === "save_settings")[1].settings;
  assert.equal(settings.active_profile, settings.profiles[1].id);
  assert.ok(!JSON.stringify(settings).includes("fixture-only"));
  assert.equal(ui.el("profile-key").value, "fixture-only");
  ui.click("save-key");
  await ui.flush();
  assert.deepEqual(ui.calls.at(-1), ["set_profile_key", { profile_id: "p2", key: "fixture-only" }]);
  assert.equal(ui.el("profile-key").value, "");
  assert.equal(ui.el("key-status").textContent, "Key saved");
  ui.click("remove-key");
  await ui.accept();
  assert.equal(ui.el("key-status").textContent, "No key saved");
  ui.click("delete-profile");
  await ui.accept();
  ui.click("save-settings");
  await ui.flush();
  assert.equal(ui.calls.at(-1)[1].settings.active_profile, "p");
});

test("Rewrite creates, edits, renames, selects, resets and deletes instruction files", async (t) => {
  const files = new Map([["default.md", "default"], ["sample.md", "sample"]]);
  let selected = "default.md";
  const list = () => ({ files: [...files.keys()].map((name) => ({ name, link: false })), selected: `/test/config/instructions/${selected}`, selected_name: selected });
  const ui = await page(t, (cmd, args) => {
    switch (cmd) {
      case "list_instructions": return list();
      case "read_instruction": return { path: args.name ?? selected, content: files.get(args.name ?? selected) };
      case "create_instruction":
        assert.ok(args.content.trim(), "Backend requires initial content for a new file");
        files.set(`${args.name}.md`, args.content); return list();
      case "save_instruction": files.set(args.name, args.content); return null;
      case "rename_instruction": files.set(`${args.to}.md`, files.get(args.from)); files.delete(args.from); return list();
      case "select_instruction": selected = args.name; return list();
      case "delete_instruction": files.delete(args.name); return list();
      case "reset_default_instruction": files.set("default.md", "built-in"); return null;
      case "save_settings": return { ...fixture, ...args.settings };
      default: return null;
    }
  });
  ui.go("rewrite");
  await ui.flush();
  assert.ok(ui.el("instruction-text"), "Rewrite should provide an instruction editor");
  ui.input("instruction-name", "persian");
  ui.click("create-instruction");
  await ui.flush();
  const persian = "لطفاً متن را بازنویسی کن.";
  assert.equal(ui.el("instruction-text").dir, "auto");
  ui.input("instruction-text", persian);
  assert.match(ui.el("save-status").textContent, /unsaved/i);
  ui.click("save-instruction");
  await ui.flush();
  assert.equal(files.get("persian.md"), persian);
  ui.input("instruction-name", "renamed");
  ui.click("rename-instruction");
  await ui.flush();
  assert.equal(ui.el("instruction-text").value, persian);
  ui.click("select-instruction");
  await ui.flush();
  assert.equal(selected, "renamed.md");
  assert.equal(ui.el("delete-instruction").disabled, true);
  ui.input("instruction-list", "sample.md", "change");
  await ui.flush();
  ui.click("delete-instruction");
  await ui.accept();
  assert.equal(files.has("sample.md"), false);
  ui.click("reset-default-instruction");
  await ui.accept();
  assert.equal(files.get("default.md"), "built-in");
  ui.go("advanced");
  ui.input("proxy-url", "http://127.0.0.1:8000");
  ui.click("save-settings");
  await ui.flush();
  assert.equal(ui.calls.at(-1)[1].settings.instruction_file, list().selected);
});

test("destructive actions wait for an answer and do nothing when declined", async (t) => {
  const files = ["default.md", "other.md", "third.md"].map((name) => ({ name, link: false }));
  const ui = await page(t, (cmd, args) => {
    if (cmd === "list_instructions") return { files, selected: "/test/config/instructions/default.md", selected_name: "default.md" };
    if (cmd === "read_instruction") return { path: args.name, content: `text of ${args.name}` };
    return null;
  });
  const sent = () => ui.calls.map(([cmd]) => cmd).filter((cmd) => /remove|delete|reset|create/.test(cmd));
  ui.click("remove-key");
  await ui.flush();
  assert.deepEqual(sent(), []);
  await ui.decline();
  ui.click("add-profile");
  ui.click("delete-profile");
  await ui.decline();
  assert.equal(ui.el("profile-list").options.length, 2);

  ui.go("rewrite");
  await ui.flush();
  ui.input("instruction-list", "other.md", "change");
  await ui.flush();
  ui.click("delete-instruction");
  await ui.decline();
  ui.click("reset-default-instruction");
  await ui.decline();
  ui.click("delete-instruction");
  ui.el("confirm-action").close(); // What Escape does.
  await ui.flush();

  ui.input("instruction-text", "my draft");
  ui.input("instruction-name", "new");
  ui.click("create-instruction");
  await ui.decline();
  ui.input("instruction-list", "third.md", "change");
  await ui.decline();
  assert.equal(ui.el("instruction-text").value, "my draft");
  assert.equal(ui.el("instruction-list").value, "other.md");
  assert.deepEqual(sent(), []);

  ui.input("instruction-list", "third.md", "change");
  await ui.accept();
  assert.equal(ui.el("instruction-text").value, "text of third.md");
});

test("a build without dictation says so and asks for no packs", async (t) => {
  const ui = await page(t, null, { ...fixture, dictation_available: false });
  ui.go("dictation");
  await ui.flush();
  assert.equal(ui.el("dictation-unavailable").hidden, false);
  assert.match(ui.el("dictation-unavailable").textContent, /not included/);
  assert.equal(ui.el("dictation-controls").hidden, true);
  assert.ok(!ui.calls.some(([cmd]) => /list_|download/.test(cmd)));
});

const catalogue = JSON.parse(readFileSync(new URL("../src-tauri/catalogue.json", import.meta.url), "utf8"));
const bundled = { name: "en-fa", source: "bundled", languages: ["en", "fa"], in_use: true };

/** What `list_languages` answers with only the bundled pack installed. */
function languageList(changes = {}) {
  return {
    languages: catalogue.languages.map(({ code, name, pack }) => {
      const ready = bundled.languages.includes(code);
      return { code, name, pack, state: ready ? (code === "en" ? "in_use" : "ready") : "download", download_size: ready ? null : catalogue.packs.find((p) => p.name === pack).gz_size };
    }),
    packs: [bundled], enabled: true, model: "en-fa", language: "en", model_languages: ["en", "fa"], auto: true,
    ...changes,
  };
}

const idle = { state: "idle", language: null, pack: null, received: 0, total: 0, applied: false, message: null };
const enabled = { ...fixture, dictation: { ...fixture.dictation, enabled: true, model: "en-fa", language: "en" } };

/** The Dictation section, with `answer` over an idle backend. */
async function dictation(t, answer = () => undefined, settings = enabled) {
  const ui = await page(t, (cmd, args) => {
    const own = answer(cmd, args);
    if (own !== undefined) return own;
    if (cmd === "list_languages") return languageList();
    if (cmd === "download_status") return idle;
    if (cmd === "save_settings") return { ...settings, ...args.settings };
    return null;
  }, settings);
  ui.go("dictation");
  await ui.flush();
  const entry = (code) => ui.win.document.querySelector(`#language-list [data-code="${code}"]`);
  const shown = () => [...ui.win.document.querySelectorAll("#language-list li")].filter((li) => !li.hidden).map((li) => li.firstElementChild.dataset.code);
  return { ...ui, entry, shown };
}

test("every catalogue language is listed with its names, code and state or size", async (t) => {
  const ui = await dictation(t);
  assert.deepEqual(ui.shown(), catalogue.languages.map(({ code }) => code));
  for (const { code, name } of catalogue.languages) {
    const text = ui.entry(code).textContent;
    assert.ok(text.includes(name) && text.includes(code), text);
    assert.ok(ui.entry(code).querySelector(".own-name").textContent, `${code} needs its own name`);
  }
  assert.match(ui.entry("en").textContent, /In use/);
  assert.equal(ui.entry("en").getAttribute("aria-current"), "true");
  assert.match(ui.entry("fa").textContent, /فارسی.*Ready/);
  const french = catalogue.packs.find((p) => p.name === "fr-de");
  assert.ok(ui.entry("fr").textContent.includes(`Download ${(french.gz_size / 1e6).toFixed(1)} MB`));
  assert.match(ui.el("section-dictation").textContent, /Hugging Face/);
});

test("search matches the English name, the own name or the code", async (t) => {
  const ui = await dictation(t);
  for (const [query, expected] of [["germ", "de"], ["Deutsch", "de"], ["francais", "fr"], ["فارسی", "fa"], ["ar-EG", "ar-EG"]]) {
    ui.input("language-search", query);
    assert.ok(ui.shown().includes(expected), query);
    assert.ok(ui.shown().length < 15, query);
  }
  ui.input("language-search", "nothing like this");
  assert.deepEqual(ui.shown(), []);
  assert.match(ui.el("language-count").textContent, /No language/i);
});

test("arrow keys move from the search box through the matches", async (t) => {
  const ui = await dictation(t);
  const press = (key) => ui.win.document.activeElement.dispatchEvent(new ui.win.KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  ui.input("language-search", "germ");
  ui.el("language-search").focus();
  press("ArrowDown");
  assert.equal(ui.win.document.activeElement, ui.entry("de"));
  press("ArrowUp");
  assert.equal(ui.win.document.activeElement, ui.el("language-search"));
});

/** A backend whose state the test moves along. */
function backend({ list = languageList(), status = idle } = {}) {
  const state = { list, status };
  const running = (language) => ({ ...idle, state: "downloading", language, pack: "fr-de", received: 8_100_000, total: 32_300_000 });
  state.answer = (cmd, args) => {
    if (cmd === "list_languages") return structuredClone(state.list);
    if (cmd === "download_status") return { ...state.status };
    if (cmd === "cancel_download") return (state.status = { ...state.status, state: "cancelled" });
    if (cmd !== "choose_language") return undefined;
    const entry = state.list.languages.find((l) => l.code === args.language);
    if (entry?.state === "download") return (state.status = running(args.language));
    state.use(args.language, args.pack ?? entry?.pack ?? state.list.model);
    return { ...idle, state: "done", language: args.language, applied: true };
  };
  state.use = (language, model) => {
    Object.assign(state.list, { language, model });
    for (const entry of state.list.languages) {
      if (entry.code === language) entry.state = "in_use";
      else if (entry.state === "in_use") entry.state = "ready";
    }
  };
  return state;
}

/** Waits for the page to poll. */
async function until(condition) {
  for (let i = 0; i < 300 && !condition(); i++) await new Promise((resolve) => setTimeout(resolve, 10));
  assert.ok(condition(), "the page did not get there");
}

const sentOf = (ui, name) => ui.calls.filter(([cmd]) => cmd === name).map(([, args]) => args);

test("choosing an installed language takes effect without Save and keeps other edits", async (t) => {
  const server = backend();
  const ui = await dictation(t, server.answer);
  ui.entry("fa").click();
  await ui.flush();
  assert.deepEqual(sentOf(ui, "choose_language"), [{ language: "fa", pack: null }]);
  assert.match(ui.entry("fa").textContent, /In use/);
  assert.equal(ui.el("save-status").textContent, "No unsaved changes");
  assert.equal(ui.el("save-settings").disabled, true);
  assert.equal(ui.el("download-panel").hidden, true);

  ui.go("advanced");
  ui.input("proxy-url", "http://127.0.0.1:8000");
  ui.go("dictation");
  ui.entry("en").click();
  await ui.flush();
  assert.equal(ui.el("proxy-url").value, "http://127.0.0.1:8000");
  assert.match(ui.el("save-status").textContent, /unsaved/i);
  assert.equal(sentOf(ui, "save_settings").length, 0);
  ui.click("save-settings");
  await ui.flush();
  const [{ settings }] = sentOf(ui, "save_settings");
  assert.equal(settings.keep_language, true);
  assert.equal(settings.dictation.language, "en");
});

test("a download shows progress in MB, then the language in use", async (t) => {
  const server = backend();
  const ui = await dictation(t, server.answer);
  ui.entry("fr").click();
  await ui.flush();
  assert.equal(ui.el("download-panel").hidden, false);
  assert.match(ui.el("download-title").textContent, /Downloading French from Hugging Face/);
  assert.equal(ui.el("download-amount").textContent, "8.1 of 32.3 MB");
  assert.equal(ui.el("download-progress").value, 8_100_000);
  assert.equal(ui.el("cancel-download").hidden, false);
  assert.equal(ui.el("retry-download").hidden, true);

  server.status = { ...server.status, received: 16_000_000 };
  await until(() => ui.el("download-amount").textContent === "16.0 of 32.3 MB");

  server.use("fr", "fr-de");
  server.status = { ...server.status, state: "done", applied: true };
  await until(() => /In use/.test(ui.entry("fr").textContent));
  assert.match(ui.el("download-title").textContent, /French is in use/);
  assert.equal(ui.el("cancel-download").hidden, true);
  assert.equal(ui.el("download-progress").hidden, true);
  assert.equal(ui.el("save-status").textContent, "No unsaved changes");
});

test("a download can be cancelled, and a failed one says why and can be retried", async (t) => {
  const server = backend();
  const ui = await dictation(t, server.answer);
  ui.entry("fr").click();
  await ui.flush();
  ui.click("cancel-download");
  await until(() => /cancelled/i.test(ui.el("download-title").textContent));
  assert.equal(sentOf(ui, "cancel_download").length, 1);

  ui.click("retry-download");
  await ui.flush();
  server.status = { ...server.status, state: "failed", message: "Network error: check the connection" };
  await until(() => !ui.el("retry-download").hidden);
  assert.match(ui.el("download-problem").textContent, /Network error/);
  assert.match(ui.el("download-title").textContent, /French was not downloaded/);
  assert.match(ui.entry("fr").textContent, /Download/);

  ui.click("retry-download");
  await ui.flush();
  assert.equal(sentOf(ui, "choose_language").length, 3);
  assert.equal(ui.el("download-problem").textContent, "");
});

test("opening the window during a download shows it and follows it to the end", async (t) => {
  const server = backend({ status: { ...idle, state: "downloading", language: "de", pack: "fr-de", received: 1_000_000, total: 32_300_000 } });
  const ui = await dictation(t, server.answer);
  assert.match(ui.el("download-title").textContent, /German/);
  assert.equal(ui.el("download-amount").textContent, "1.0 of 32.3 MB");
  server.status = { ...server.status, state: "done", applied: false, message: "The language is installed and ready, but not selected: you chose another" };
  await until(() => /not selected/.test(ui.el("download-title").textContent));
});

test("a refused choice says why and leaves the list as it was", async (t) => {
  const ui = await dictation(t, (cmd) => {
    if (cmd === "choose_language") throw { code: "busy", message: "Another language is downloading", fields: [] };
  });
  ui.entry("sv").click();
  await ui.flush();
  assert.match(ui.el("language-error").textContent, /Another language/);
  assert.match(ui.entry("en").textContent, /In use/);
});

test("Automatic names the current pack's languages", async (t) => {
  const server = backend();
  const ui = await dictation(t, server.answer);
  assert.match(ui.el("automatic-help").textContent, /English, Persian/);
  assert.match(ui.el("current-language").textContent, /English/);
  ui.click("automatic-language");
  await ui.flush();
  assert.deepEqual(sentOf(ui, "choose_language"), [{ language: "auto", pack: null }]);
  assert.equal(ui.el("automatic-language").getAttribute("aria-current"), "true");
  assert.match(ui.el("current-language").textContent, /Automatic/);
});

test("Automatic is unavailable without the detector", async (t) => {
  const ui = await dictation(t, backend({ list: languageList({ auto: false }) }).answer);
  assert.equal(ui.el("automatic-language").disabled, true);
  assert.match(ui.el("automatic-help").textContent, /tinylid\.bin/);
});

test("a missing current pack is said, and a language can still be chosen", async (t) => {
  const ui = await dictation(t, backend({ list: languageList({ model: "gone", packs: [{ ...bundled, in_use: false }], model_languages: [] }) }).answer);
  assert.match(ui.el("current-language").textContent, /“gone” is missing/);
  assert.equal(ui.el("automatic-language").disabled, true);
  assert.equal(ui.entry("fa").disabled, false);
});

test("hand-added packs can be used; only downloaded ones not in use can be removed", async (t) => {
  const packs = [
    bundled,
    { name: "mine", source: "added", languages: ["en", "zz-local"], in_use: false },
    { name: "fr-de", source: "downloaded", languages: ["fr", "de"], in_use: false },
    { name: "broken", source: "added", languages: [], in_use: false },
  ];
  const server = backend({ list: languageList({ packs }) });
  const ui = await dictation(t, (cmd, args) => {
    if (cmd === "remove_language_pack") return (server.list = { ...server.list, packs: packs.filter((p) => p.name !== args.pack) });
    return server.answer(cmd, args);
  });
  const item = (name) => [...ui.el("pack-list").children].find((li) => li.querySelector(".name").textContent === name);
  const buttonOf = (name, label) => [...item(name).querySelectorAll("button")].find((b) => b.textContent === label);
  assert.equal(item("en-fa"), undefined, "bundled packs are not managed here");
  assert.equal(buttonOf("mine", "Remove"), undefined);
  assert.match(item("broken").textContent, /does not load/);

  buttonOf("mine", "zz-local").click();
  await ui.flush();
  assert.deepEqual(sentOf(ui, "choose_language"), [{ language: "zz-local", pack: "mine" }]);

  buttonOf("fr-de", "Remove").click();
  await ui.decline();
  assert.equal(sentOf(ui, "remove_language_pack").length, 0);
  buttonOf("fr-de", "Remove").click();
  await ui.accept();
  assert.deepEqual(sentOf(ui, "remove_language_pack"), [{ pack: "fr-de" }]);
  assert.equal(item("fr-de"), undefined);
});

test("with dictation off the list says so and can turn it on, keeping other edits unsaved", async (t) => {
  const off = { ...enabled, dictation: { ...enabled.dictation, enabled: false } };
  const ui = await dictation(t, backend({ list: languageList({ enabled: false }) }).answer, off);
  assert.equal(ui.el("dictation-off").hidden, false);
  ui.go("advanced");
  ui.input("proxy-url", "http://127.0.0.1:8000");
  ui.go("dictation");
  ui.click("turn-on-dictation");
  await ui.flush();
  const [{ settings }] = sentOf(ui, "save_settings");
  assert.equal(settings.dictation.enabled, true);
  assert.equal(settings.proxy_url, null);
  assert.equal(ui.el("dictation-off").hidden, true);
  assert.equal(ui.el("dictation-enabled").checked, true);
  assert.equal(ui.el("proxy-url").value, "http://127.0.0.1:8000");
  assert.match(ui.el("save-status").textContent, /unsaved/i);
});

test("keyboard focus stays in place when the controls under it change", async (t) => {
  const packs = [bundled, { name: "mine", source: "added", languages: ["en", "zz-local"], in_use: false }];
  const server = backend({ list: languageList({ packs }) });
  const ui = await dictation(t, server.answer);
  const focused = () => ui.win.document.activeElement;
  const use = () => ui.el("pack-list").querySelector('[aria-label="Use zz-local from mine"]');
  use().focus();
  use().click();
  await ui.flush();
  assert.equal(focused(), use());

  ui.entry("fr").focus();
  ui.entry("fr").click();
  await ui.flush();
  assert.equal(focused(), ui.entry("fr"));
  ui.el("cancel-download").focus();
  ui.click("cancel-download");
  await until(() => focused() === ui.el("retry-download"));
  ui.click("retry-download");
  await until(() => focused() === ui.el("cancel-download"));
});

test("each language's own name is marked with its language", async (t) => {
  const ui = await dictation(t);
  for (const [code, lang] of [["de", "de"], ["ar-EG", "ar"], ["zh-Hant", "zh-Hant"], ["sr_latn", "sr-Latn"]]) {
    assert.equal(ui.entry(code).querySelector(".own-name").lang, lang, code);
  }
});

test("an installed language chosen during a download leaves the download showing", async (t) => {
  const server = backend();
  const ui = await dictation(t, server.answer);
  ui.entry("fr").click();
  await ui.flush();
  ui.entry("fa").click();
  await ui.flush();
  assert.match(ui.entry("fa").textContent, /In use/);
  assert.equal(ui.el("download-panel").hidden, false);
  assert.match(ui.el("download-title").textContent, /French/);
});

test("the page says the list is loading until it arrives", async (t) => {
  let arrive;
  const ui = await dictation(t, (cmd) => cmd === "list_languages" ? new Promise((resolve) => { arrive = resolve; }) : undefined);
  assert.equal(ui.el("language-count").textContent, "Loading languages…");
  arrive(languageList());
  await ui.flush();
  assert.equal(ui.el("language-count").textContent, "");
});

test("hotkey recording waits for suspension and key release; Escape cancels", async (t) => {
  const ui = await page(t, (cmd, args) => {
    if (cmd === "suspend_hotkeys") return { lease_ms: 10000 };
    if (cmd === "save_settings") return { ...fixture, ...args.settings };
    return null;
  });
  ui.go("rewrite");
  await ui.flush();
  assert.ok(ui.el("record-rewrite"), "Rewrite should provide a shortcut recorder");
  function key(type, code, ctrlKey = false) {
    ui.win.dispatchEvent(new ui.win.KeyboardEvent(type, { code, ctrlKey, cancelable: true }));
  }
  ui.click("record-rewrite");
  key("keydown", "KeyQ", true);
  await ui.flush();
  assert.equal(ui.calls.at(-1)[0], "suspend_hotkeys");
  key("keydown", "Escape");
  await ui.flush();
  assert.equal(ui.calls.at(-1)[0], "resume_hotkeys");
  assert.match(ui.el("rewrite-shortcut").textContent, /R$/);
  ui.click("record-rewrite");
  await ui.flush();
  key("keydown", "KeyJ", true);
  key("keyup", "KeyJ", true);
  assert.equal(ui.calls.at(-1)[0], "suspend_hotkeys", "Do not re-register while a modifier is held");
  key("keyup", "ControlLeft");
  await ui.flush();
  assert.equal(ui.calls.at(-1)[0], "resume_hotkeys");
  ui.click("save-settings");
  await ui.flush();
  assert.deepEqual(ui.calls.at(-1)[1].settings.hotkey, { modifiers: ["ctrl"], key: "j" });
  ui.go("dictation");
  ui.click("record-dictation");
  await ui.flush();
  ui.win.dispatchEvent(new ui.win.Event("blur"));
  await ui.flush();
  assert.equal(ui.calls.at(-1)[0], "resume_hotkeys");
});

test("closing checks the unsaved draft before closing the native window", async (t) => {
  const ui = await page(t);
  ui.go("advanced");
  ui.input("proxy-url", "http://127.0.0.1:8000");
  const close = () => assert.equal(ui.win.dispatchEvent(new ui.win.Event("ghostwriter-close-requested", { cancelable: true })), false);
  close();
  assert.ok(ui.el("confirm-discard")?.open, "Native close should show an unsaved-changes dialog");
  ui.click("keep-editing");
  assert.ok(!ui.calls.some(([cmd]) => cmd === "close_settings_window"));
  assert.equal(ui.el("proxy-url").value, "http://127.0.0.1:8000");
  close();
  ui.click("discard-close");
  await ui.flush();
  assert.deepEqual(ui.calls.at(-1), ["close_settings_window", undefined]);
});

test("settings that load are ready", async () => {
  const api = createApi(recorder(async () => view).invoke);
  assert.deepEqual(await loadSettings(api), { kind: "ready", view });
});

test("a config.json that does not parse is its own state", async () => {
  const broken = { ...view, config_error: "expected value at line 1" };
  const api = createApi(recorder(async () => broken).invoke);
  assert.deepEqual(await loadSettings(api), { kind: "unreadable", view: broken });
});

test("a failed load is an error with the message to show", async () => {
  const api = createApi(recorder(() => Promise.reject("not allowed")).invoke);
  assert.deepEqual(await loadSettings(api), {
    kind: "error",
    error: { code: "internal", message: "not allowed", fields: [] },
  });
});
