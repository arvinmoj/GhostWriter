import type { Profile, SettingsView } from "./api.ts";
import type { Page } from "./page.ts";

export function bindProviders({ api, el, input, button, text, options, draft, changed, renderErrors, action, ask }: Page) {
  const controls = {
    name: input("profile-name"), provider: el<HTMLSelectElement>("profile-provider"),
    model: input("profile-model"), api_base_url: input("profile-base-url"),
  };
  const list = el<HTMLSelectElement>("profile-list");
  const key = input("profile-key");
  const pendingKeys = new Map<string, string>();
  let editing = "";
  let serial = 0;
  const index = () => draft().profiles.findIndex((profile) => profile.id === editing);
  const current = () => draft().profiles[index()];
  const field = (name: string) => `profiles.${index()}.${name}`;
  const persisted = () => !editing.startsWith("new-");

  function refreshList() {
    options("profile-list", draft().profiles.map((p) => [p.id, `${p.name || "Unnamed profile"}${p.id === draft().active_profile ? " (active)" : ""}`]), editing);
  }

  function refreshKey() {
    const profile = current();
    text("key-status", profile.has_key ? "Key saved" : "No key saved");
    text("key-help", persisted() ? "Blank keeps the saved key. Save key and Remove key take effect immediately." : "Save settings to create this profile before saving its key.");
    button("save-key").disabled = !persisted() || !key.value.trim();
    button("remove-key").disabled = !profile.has_key;
    button("test-connection").disabled = !profile.has_key && !key.value.trim();
  }

  function render() {
    const profile = current();
    refreshList();
    for (const [name, control] of Object.entries(controls)) {
      control.value = profile[name as keyof typeof controls] ?? "";
      control.dataset.field = field(name);
    }
    key.value = pendingKeys.get(editing) ?? "";
    refreshKey();
    const active = editing === draft().active_profile;
    button("activate-profile").disabled = active;
    text("activate-profile", active ? "Active for rewriting" : "Use for rewriting");
    button("delete-profile").disabled = draft().profiles.length <= 1;
    renderErrors();
  }

  list.onchange = () => { editing = list.value; render(); };
  controls.name.oninput = () => { current().name = controls.name.value; refreshList(); changed(field("name")); };
  controls.provider.onchange = () => { current().provider = controls.provider.value as Profile["provider"]; changed(field("provider")); };
  controls.model.oninput = () => { current().model = controls.model.value; changed(field("model")); };
  controls.api_base_url.oninput = () => { current().api_base_url = controls.api_base_url.value || null; changed(field("api_base_url")); };
  key.oninput = () => {
    if (key.value) pendingKeys.set(editing, key.value);
    else pendingKeys.delete(editing);
    refreshKey();
    changed("api_key");
  };
  button("add-profile").onclick = () => {
    editing = `new-${++serial}`;
    draft().profiles.push({ id: editing, name: "", provider: "openrouter", model: "", api_base_url: null, has_key: false });
    render();
    changed("profiles");
    controls.name.focus();
  };
  button("activate-profile").onclick = () => { draft().active_profile = editing; render(); changed("active_profile"); };
  button("delete-profile").onclick = async () => {
    if (!await ask("Delete this profile? The profile and its saved key are removed when you save settings.", "Delete profile")) return;
    draft().profiles.splice(index(), 1);
    pendingKeys.delete(editing);
    if (editing === draft().active_profile) draft().active_profile = draft().profiles[0].id;
    editing = draft().active_profile;
    // Profile validation paths are indexed; errors for the old list are stale.
    draft().profiles.forEach((_, i) => Object.keys(controls).forEach((name) => changed(`profiles.${i}.${name}`)));
    render();
    changed("profiles");
  };
  async function applyKey(work: () => Promise<SettingsView>, message: string) {
    const view = await work();
    current().has_key = view.profiles.find((p) => p.id === editing)?.has_key ?? false;
    pendingKeys.delete(editing);
    render();
    text("action-status", message);
  }
  button("save-key").onclick = () => void action(() => applyKey(() => api.setProfileKey(editing, key.value), "API key saved."));
  button("remove-key").onclick = async () => {
    if (await ask("Remove the saved API key now?", "Remove key")) void action(() => applyKey(() => api.removeProfileKey(editing), "API key removed."));
  };
  button("test-connection").onclick = () => void action(async () => {
    const { has_key: _, ...profile } = current();
    text("action-status", "Testing connection…");
    await api.testConnection(profile, key.value.trim() ? key.value : null, draft().proxy_url);
    text("action-status", "Connection succeeded.");
  }, { mapField: (name) => name === "model" || name === "api_base_url" ? field(name) : name });

  return {
    dirty: () => pendingKeys.size > 0,
    load() { editing = draft().active_profile; render(); },
    saved(previous: Profile[]) {
      // Backend returns permanent IDs in the same order as the submitted profiles.
      previous.forEach((profile, i) => {
        const id = draft().profiles[i].id;
        if (profile.id === id) return;
        const value = pendingKeys.get(profile.id);
        if (value !== undefined) pendingKeys.set(id, value);
        pendingKeys.delete(profile.id);
        if (editing === profile.id) editing = id;
      });
      render();
    },
  };
}
