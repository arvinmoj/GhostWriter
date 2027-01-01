// The commands of docs/settings-ui-api.md, typed. `createApi` takes Tauri's
// `invoke` as an argument, so the tests can run this without Tauri.

export type Provider = "openrouter" | "google";
export type Hotkey = { modifiers: string[]; key: string };
export type Dictation = { enabled: boolean; hotkey: Hotkey; model: string; language: string };

export type Profile = {
  id: string;
  name: string;
  provider: Provider;
  model: string;
  api_base_url: string | null;
};

/** What the Save button sends. */
export type SettingsUpdate = {
  profiles: Profile[];
  active_profile: string;
  instruction_file: string;
  hotkey: Hotkey;
  proxy_url: string | null;
  dictation: Dictation;
  /** The pack and language are the file's: only `chooseLanguage` changes them. */
  keep_language?: boolean;
};

export type SettingsView = Omit<SettingsUpdate, "profiles"> & {
  profiles: (Profile & { has_key: boolean })[];
  dictation_available: boolean;
  config_dir: string;
  version: string;
  config_error: string | null;
};

export type InstructionList = {
  files: { name: string; link: boolean }[];
  selected: string;
  selected_name: string | null;
};

export type InstructionText = { path: string; content: string };
export type Pack = { name: string; user: boolean };
export type PackLanguages = { auto: boolean; languages: string[] };

export type LanguageEntry = {
  code: string;
  name: string;
  state: "in_use" | "ready" | "download";
  pack: string;
  download_size: number | null;
};
export type InstalledPack = { name: string; source: "bundled" | "downloaded" | "added"; languages: string[]; in_use: boolean };
export type LanguageList = {
  languages: LanguageEntry[];
  packs: InstalledPack[];
  enabled: boolean;
  model: string;
  language: string;
  model_languages: string[];
  auto: boolean;
};
export type DownloadStatus = {
  state: "idle" | "downloading" | "unpacking" | "checking" | "installing" | "done" | "failed" | "cancelled";
  language: string | null;
  pack: string | null;
  received: number;
  total: number;
  applied: boolean;
  message: string | null;
};

export type ErrorCode =
  | "validation"
  | "config_unreadable"
  | "not_found"
  | "connection"
  | "models"
  | "unavailable"
  | "instruction"
  | "busy"
  | "hotkey"
  | "io"
  | "internal";

export type ApiError = {
  code: ErrorCode;
  message: string;
  fields: { field: string; message: string }[];
};

/** A rejected command as an `ApiError`: Tauri's own refusals are plain strings. */
export function toApiError(error: unknown): ApiError {
  if (typeof error === "object" && error !== null && "code" in error && "fields" in error) {
    return error as ApiError;
  }
  const message = error instanceof Error ? error.message : String(error);
  return { code: "internal", message, fields: [] };
}

export type Invoke = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;

/** Every method rejects with an `ApiError`. */
export function createApi(invoke: Invoke) {
  async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
    try {
      return (await invoke(cmd, args)) as T;
    } catch (error) {
      throw toApiError(error);
    }
  }

  return {
    getSettings: () => call<SettingsView>("get_settings"),
    openConfigFolder: () => call<null>("open_config_folder"),
    closeSettingsWindow: () => call<null>("close_settings_window"),
    saveSettings: (settings: SettingsUpdate) => call<SettingsView>("save_settings", { settings }),
    suspendHotkeys: () => call<{ lease_ms: number }>("suspend_hotkeys"),
    resumeHotkeys: () => call<null>("resume_hotkeys"),
    setProfileKey: (profileId: string, key: string) =>
      call<SettingsView>("set_profile_key", { profile_id: profileId, key }),
    removeProfileKey: (profileId: string) =>
      call<SettingsView>("remove_profile_key", { profile_id: profileId }),
    testConnection: (profile: Profile, key: string | null, proxyUrl: string | null) =>
      call<null>("test_connection", { profile, key, proxy_url: proxyUrl }),
    listPacks: () => call<Pack[]>("list_packs"),
    listPackLanguages: (model: string) => call<PackLanguages>("list_pack_languages", { model }),
    listLanguages: () => call<LanguageList>("list_languages"),
    chooseLanguage: (language: string, pack: string | null = null) =>
      call<DownloadStatus>("choose_language", { language, pack }),
    downloadStatus: () => call<DownloadStatus>("download_status"),
    cancelDownload: () => call<DownloadStatus>("cancel_download"),
    removeLanguagePack: (pack: string) => call<LanguageList>("remove_language_pack", { pack }),
    listInstructions: () => call<InstructionList>("list_instructions"),
    readInstruction: (name: string | null) => call<InstructionText>("read_instruction", { name }),
    saveInstruction: (name: string | null, content: string) =>
      call<null>("save_instruction", { name, content }),
    createInstruction: (name: string, content: string) =>
      call<InstructionList>("create_instruction", { name, content }),
    renameInstruction: (from: string, to: string) =>
      call<InstructionList>("rename_instruction", { from, to }),
    deleteInstruction: (name: string) => call<InstructionList>("delete_instruction", { name }),
    selectInstruction: (name: string) => call<InstructionList>("select_instruction", { name }),
    resetDefaultInstruction: () => call<null>("reset_default_instruction"),
  };
}

export type Api = ReturnType<typeof createApi>;
