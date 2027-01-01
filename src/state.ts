import { toApiError, type Api, type ApiError, type SettingsView } from "./api.ts";

export type LoadState =
  | { kind: "loading" }
  | { kind: "error"; error: ApiError }
  /** config.json does not parse: show why, and never offer to save. */
  | { kind: "unreadable"; view: SettingsView }
  | { kind: "ready"; view: SettingsView };

export async function loadSettings(api: Api): Promise<LoadState> {
  try {
    const view = await api.getSettings();
    return { kind: view.config_error === null ? "ready" : "unreadable", view };
  } catch (error) {
    return { kind: "error", error: toApiError(error) };
  }
}
