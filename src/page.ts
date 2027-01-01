import { toApiError, type Api, type ApiError, type SettingsUpdate, type SettingsView } from "./api.ts";
import { loadSettings } from "./state.ts";
import { bindProviders } from "./providers.ts";
import { bindInstructions } from "./rewrite.ts";
import { bindDictation } from "./dictation.ts";
import { bindHotkeys } from "./hotkeys.ts";

type ActionOptions = { saving?: boolean; mapField?: (field: string) => string };
export type Page = {
  win: Window;
  api: Api;
  el: <T extends HTMLElement = HTMLElement>(id: string) => T;
  input: (id: string) => HTMLInputElement;
  button: (id: string) => HTMLButtonElement;
  text: (id: string, value: string) => void;
  options: (id: string, entries: [string, string][], value: string) => void;
  draft: () => SettingsView;
  changed: (field: string) => void;
  /** The pack and language now in config.json; they are not unsaved edits. */
  chosen: (model: string, language: string) => void;
  savedEnabled: () => boolean;
  /** Saves "dictation is on" alone, leaving other edits unsaved. */
  turnOnDictation: () => Promise<void>;
  renderErrors: () => void;
  action: (work: () => Promise<void>, options?: ActionOptions) => Promise<void>;
  /** Use this, not win.confirm(): Tauri's dialog plugin makes that async, so its result is always truthy. */
  ask: (question: string, yes: string) => Promise<boolean>;
};

function updateOf(view: SettingsView): SettingsUpdate {
  const { active_profile, instruction_file, hotkey, proxy_url, dictation } = view;
  return { profiles: view.profiles.map(({ has_key: _, ...profile }) => profile), active_profile, instruction_file, hotkey, proxy_url, dictation, keep_language: true };
}

export async function mountSettings(win: Window, api: Api) {
  const doc = win.document;
  function el<T extends HTMLElement = HTMLElement>(id: string): T {
    const node = doc.getElementById(id);
    if (!node) throw new Error(`Missing settings control: ${id}`);
    return node as T;
  }
  const input = (id: string) => el<HTMLInputElement>(id);
  const button = (id: string) => el<HTMLButtonElement>(id);
  const text = (id: string, value: string) => { el(id).textContent = value; };
  function options(id: string, entries: [string, string][], value: string) {
    const select = el<HTMLSelectElement>(id);
    select.replaceChildren(...entries.map(([key, label]) => {
      const option = doc.createElement("option");
      option.value = key;
      option.textContent = label;
      return option;
    }));
    select.value = value;
  }
  const links = [...doc.querySelectorAll<HTMLButtonElement>("nav button")];
  let draft: SettingsView | undefined;
  let baseline: SettingsUpdate;
  let busy = false;
  let saving = false;
  let saved = false;
  let closeAfterRecording = false;
  let errors: ApiError["fields"] = [];
  const fields = el<HTMLFieldSetElement>("settings-fields");
  const configChanged = () => draft !== undefined && JSON.stringify(updateOf(draft)) !== JSON.stringify(baseline);
  const dirty = () => configChanged() || providers.dirty() || instructions.dirty();

  function showSection(name: string) {
    for (const link of links) {
      const current = link.dataset.section === name;
      if (current) link.setAttribute("aria-current", "page");
      else link.removeAttribute("aria-current");
      el(`section-${link.dataset.section}`).hidden = !current;
    }
    doc.querySelector("main")!.scrollTop = 0;
    if (name === "rewrite" && draft) instructions.visit();
    if (name === "dictation" && draft) void dictation.visit();
  }

  function refresh() {
    fields.disabled = busy || !!draft?.config_error;
    button("save-settings").disabled = busy || !configChanged() || !!draft?.config_error;
    text("save-status", saving ? "Saving settings…" : dirty() ? "Unsaved changes" : saved ? "Settings saved" : "No unsaved changes");
  }

  function renderErrors() {
    doc.querySelectorAll(".field-error").forEach((node) => node.remove());
    doc.querySelectorAll<HTMLElement>("[data-field]").forEach((node) => {
      const id = `${node.id}-error`;
      const descriptions = (node.getAttribute("aria-describedby") ?? "").split(/\s+/).filter((value) => value && value !== id);
      const error = errors.find(({ field }) => field === node.dataset.field);
      if (error) {
        node.setAttribute("aria-invalid", "true");
        const note = doc.createElement("p");
        note.id = id;
        note.className = "field-error";
        note.textContent = error.message;
        node.after(note);
        descriptions.push(id);
      } else node.removeAttribute("aria-invalid");
      if (descriptions.length) node.setAttribute("aria-describedby", descriptions.join(" "));
      else node.removeAttribute("aria-describedby");
    });
  }

  function changed(field: string) {
    errors = errors.filter((error) => error.field !== field);
    renderErrors();
    refresh();
  }

  async function action(work: () => Promise<void>, options: ActionOptions = {}) {
    if (busy) return;
    busy = true;
    saving = !!options.saving;
    errors = [];
    text("action-error", "");
    text("action-status", "");
    renderErrors();
    refresh();
    try {
      await work();
    } catch (reason) {
      text("action-status", "");
      const error = toApiError(reason);
      errors = error.fields.map((item) => ({ ...item, field: options.mapField?.(item.field) ?? item.field }));
      text("action-error", [error.message, ...errors.map((item) => item.message)].filter((value, i, all) => all.indexOf(value) === i).join(" "));
      renderErrors();
    } finally {
      busy = false;
      saving = false;
      refresh();
      if (closeAfterRecording) {
        closeAfterRecording = false;
        requestClose();
      }
    }
  }

  function ask(question: string, yes: string) {
    const dialog = el<HTMLDialogElement>("confirm-action");
    if (dialog.open) return Promise.resolve(false);
    text("confirm-question", question);
    text("confirm-yes", yes);
    return new Promise<boolean>((resolve) => {
      button("confirm-yes").onclick = () => { resolve(true); dialog.close(); };
      button("confirm-no").onclick = () => dialog.close();
      dialog.onclose = () => resolve(false); // Also Escape.
      dialog.showModal();
    });
  }

  async function load() {
    el("loading").hidden = false;
    el("load-error").hidden = el("config-error").hidden = el("sections").hidden = el("save-bar").hidden = true;
    const state = await loadSettings(api);
    el("loading").hidden = true;
    if (state.kind === "error") {
      el("load-error").hidden = false;
      text("load-error-message", state.error.message);
    } else if (state.kind === "unreadable") {
      el("config-error").hidden = false;
      text("config-error-message", state.view.config_error ?? "");
      text("config-error-folder", state.view.config_dir);
    } else if (state.kind === "ready") {
      draft = state.view;
      baseline = structuredClone(updateOf(draft));
      input("proxy-url").value = draft.proxy_url ?? "";
      text("config-folder", draft.config_dir);
      text("app-version", draft.version);
      providers.load();
      dictation.render();
      hotkeys.render();
      el("sections").hidden = el("save-bar").hidden = false;
      refresh();
      showSection(links.find((link) => link.hasAttribute("aria-current"))?.dataset.section ?? "providers");
    }
  }

  function chosen(model: string, language: string) {
    for (const { dictation } of [draft!, baseline]) Object.assign(dictation, { model, language });
    refresh();
  }
  const turnOnDictation = () => action(async () => {
    const dictation = { ...baseline.dictation, enabled: true };
    await api.saveSettings({ ...baseline, dictation });
    baseline.dictation = dictation;
    draft!.dictation.enabled = true;
  }, { saving: true });

  const page: Page = { win, api, el, input, button, text, options, draft: () => draft!, changed, chosen, savedEnabled: () => !!baseline?.dictation.enabled, turnOnDictation, renderErrors, action, ask };
  const providers = bindProviders(page);
  const instructions = bindInstructions(page, (path) => {
    baseline.instruction_file = path;
    draft!.instruction_file = path;
  });
  const dictation = bindDictation(page);
  const hotkeys = bindHotkeys(page);
  const discardDialog = el<HTMLDialogElement>("confirm-discard");
  const closeWindow = () => void action(async () => { await api.closeSettingsWindow(); });
  button("keep-editing").onclick = () => discardDialog.close();
  button("discard-close").onclick = () => {
    discardDialog.close();
    closeWindow();
  };

  function requestClose() {
    if (hotkeys.recording()) {
      closeAfterRecording = true;
      hotkeys.cancel();
      return;
    }
    if (busy) {
      text("action-error", "Wait for the current operation to finish before closing Settings.");
      return;
    }
    if (dirty()) {
      if (!discardDialog.open) discardDialog.showModal();
      return;
    }
    closeWindow();
  }
  win.addEventListener("ghostwriter-close-requested", (event) => {
    event.preventDefault();
    requestClose();
  });

  input("proxy-url").addEventListener("input", () => {
    if (!draft) return;
    draft.proxy_url = input("proxy-url").value || null;
    changed("proxy_url");
  });
  button("save-settings").onclick = () => void action(async () => {
    if (!draft) return;
    const previous = draft;
    draft = await api.saveSettings(updateOf(previous));
    baseline = structuredClone(updateOf(draft));
    providers.saved(previous.profiles);
    dictation.render();
    hotkeys.render();
    input("proxy-url").value = draft.proxy_url ?? "";
    saved = true;
  }, { saving: true });
  button("open-config-folder").onclick = () => void action(async () => { await api.openConfigFolder(); });
  for (const link of links) link.onclick = () => {
    if (!busy) showSection(link.dataset.section!);
  };
  for (const node of doc.querySelectorAll<HTMLButtonElement>("button[data-reload]")) node.onclick = () => void load();
  showSection("providers");
  await load();
}
