import { toApiError, type DownloadStatus, type LanguageEntry, type LanguageList } from "./api.ts";
import { ownNames } from "./language-names.ts";
import type { Page } from "./page.ts";

const POLL_MS = 500;
const megabytes = (bytes: number) => (bytes / 1e6).toFixed(1);
/** Lower case without accents, with Arabic-keyboard Persian letters unified. */
const fold = (value: string) => value.normalize("NFD").replace(/\p{M}/gu, "").replaceAll("ي", "ی").replaceAll("ك", "ک").toLowerCase();

export function bindDictation({ win, api, el, input, button, text, draft, changed, chosen, savedEnabled, turnOnDictation, ask }: Page) {
  const doc = win.document;
  const enabled = input("dictation-enabled");
  const search = input("language-search");
  const ul = el("language-list");
  let list: LanguageList | undefined;
  let download: DownloadStatus | undefined;
  let loading = false;
  let timer: number | undefined;
  const rows = new Map<string, { item: HTMLLIElement; row: HTMLButtonElement; state: HTMLElement; keys: string }>();

  function node<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", content = "") {
    const element = doc.createElement(tag);
    element.className = className;
    element.textContent = content;
    return element;
  }

  function addRow({ code, name }: LanguageEntry) {
    const item = node("li");
    const row = node("button");
    row.type = "button";
    row.dataset.code = code;
    const own = node("bdi", "own-name", ownNames.get(code) ?? name);
    own.lang = code === "sr_latn" ? "sr-Latn" : code === "uz-Latin-Russian" ? "uz-Latn" : /^(ar|hi|mr|ku|no)-/.test(code) ? code.split("-")[0] : code;
    const state = node("span", "state");
    row.append(node("span", "name", name), " ", own, " ", node("span", "code", code), " ", state);
    row.onclick = () => void choose(code);
    item.append(row);
    ul.append(item);
    rows.set(code, { item, row, state, keys: fold(`${name}\n${own.textContent}\n${code}`) });
  }

  function filter() {
    const query = fold(search.value.trim());
    let shown = 0;
    for (const { item, keys } of rows.values()) {
      item.hidden = !keys.includes(query);
      if (!item.hidden) shown++;
    }
    text("language-count", !query ? "" : shown ? `${shown} ${shown === 1 ? "language" : "languages"} found` : "No language matches.");
  }

  function renderList() {
    if (!list) return;
    for (const entry of list.languages) {
      if (!rows.has(entry.code)) addRow(entry);
      const { row, state } = rows.get(entry.code)!;
      state.textContent = entry.state === "in_use" ? "In use" : entry.state === "ready" ? "Ready" : `Download ${megabytes(entry.download_size ?? 0)} MB`;
      if (entry.state === "in_use") row.setAttribute("aria-current", "true");
      else row.removeAttribute("aria-current");
    }
    filter();
  }

  const nameOf = (code: string) => code === "auto" ? "Automatic" : list?.languages.find((entry) => entry.code === code)?.name ?? code;
  const current = (element: HTMLElement, is: boolean) => is ? element.setAttribute("aria-current", "true") : element.removeAttribute("aria-current");
  const downloading = () => ["downloading", "unpacking", "checking", "installing"].includes(download?.state ?? "");

  function renderCurrent() {
    if (!list) return;
    const { language, model, model_languages, packs, auto } = list;
    const usable = packs.some((pack) => pack.in_use && pack.languages.length);
    text("current-language", !usable
      ? `The current pack “${model}” is missing or does not load. Choose a language to replace it.`
      : `In use: ${nameOf(language)} (pack ${model})`);
    const automatic = button("automatic-language");
    automatic.disabled = !usable || !auto;
    current(automatic, usable && language === "auto");
    text("automatic-help", !auto
      ? "Automatic needs the language detector, tinylid.bin, which is missing."
      : usable ? `Automatic chooses only among the current pack's languages: ${model_languages.map(nameOf).join(", ")}.` : "");
    el("dictation-off").hidden = savedEnabled();
  }

  function renderPacks() {
    const own = list?.packs.filter((pack) => pack.source !== "bundled") ?? [];
    el("own-packs").hidden = !own.length;
    const focused = el("pack-list").contains(doc.activeElement) ? doc.activeElement?.getAttribute("aria-label") : null;
    el("pack-list").replaceChildren(...own.map((pack) => {
      const item = node("li");
      const title = node("p");
      title.append(node("bdi", "name", pack.name), " ", node("span", "hint", pack.source === "added" ? "added by hand" : "downloaded"), pack.in_use ? " · in use" : "");
      const row = node("div", "row");
      for (const code of pack.languages) {
        const use = node("button", "", nameOf(code));
        use.type = "button";
        use.setAttribute("aria-label", `Use ${nameOf(code)} from ${pack.name}`);
        current(use, pack.in_use && list!.language === code);
        use.onclick = () => void choose(code, pack.name);
        row.append(use);
      }
      if (!pack.languages.length) row.append(node("span", "hint", "This pack does not load."));
      if (pack.source === "downloaded" && !pack.in_use) {
        const remove = node("button", "", "Remove");
        remove.type = "button";
        remove.setAttribute("aria-label", `Remove the ${pack.name} pack`);
        remove.onclick = () => void removePack(pack.name);
        row.append(remove);
      }
      item.append(title, row);
      return item;
    }));
    if (focused) [...el("pack-list").querySelectorAll("button")].find((b) => b.getAttribute("aria-label") === focused)?.focus();
  }

  function renderDownload() {
    const status = download;
    // A choice that needed no download has nothing to report here.
    el("download-panel").hidden = !status || status.state === "idle" || (status.state === "done" && !status.total);
    if (!status || status.state === "idle") return;
    const name = nameOf(status.language ?? "");
    const step = { unpacking: "Unpacking", checking: "Checking", installing: "Installing" }[status.state as string];
    const title = status.state === "downloading" ? `Downloading ${name} from Hugging Face…`
      : step ? `${step} ${name}…`
      : status.state === "failed" ? `${name} was not downloaded.`
      : status.state === "cancelled" ? `Download of ${name} cancelled.`
      : status.applied ? `${name} is in use.`
      : status.message ?? `${name} is ready.`;
    // Unchanged text is left alone, so a screen reader says it once.
    if (el("download-title").textContent !== title) text("download-title", title);
    const progress = el<HTMLProgressElement>("download-progress");
    progress.hidden = !downloading();
    progress.max = status.total || 1;
    progress.value = status.received;
    progress.setAttribute("aria-valuetext", `${megabytes(status.received)} of ${megabytes(status.total)} MB`);
    text("download-amount", downloading() ? `${megabytes(status.received)} of ${megabytes(status.total)} MB` : "");
    text("download-problem", status.state === "failed" ? status.message ?? "" : "");
    const cancel = el("cancel-download");
    const retry = el("retry-download");
    const held = doc.activeElement === cancel || doc.activeElement === retry;
    cancel.hidden = !downloading() || status.state === "installing";
    retry.hidden = status.state !== "failed" && status.state !== "cancelled";
    // Keeps a keyboard user from being dropped to the top of the page.
    if (held) (!cancel.hidden ? cancel : !retry.hidden ? retry : search).focus();
  }

  async function follow(status: DownloadStatus) {
    download = status;
    renderDownload();
    win.clearTimeout(timer);
    if (!downloading()) {
      if (status.state !== "idle") await refresh();
      return;
    }
    timer = win.setTimeout(() => void api.downloadStatus().then(follow).catch(fail), POLL_MS);
  }

  function fail(reason: unknown) {
    text("language-error", toApiError(reason).message);
  }

  async function choose(code: string, pack?: string) {
    text("language-error", "");
    try {
      const status = await api.chooseLanguage(code, pack);
      // A choice from what is installed must not hide a running download.
      if (status.state === "done" && downloading() && status.pack !== download?.pack) await refresh();
      else await follow(status);
    } catch (reason) {
      fail(reason);
    }
  }

  async function removePack(name: string) {
    if (!(await ask(`Remove the ${name} pack? You can download it again.`, "Remove pack"))) return;
    text("language-error", "");
    try {
      list = await api.removeLanguagePack(name);
      renderCurrent();
      renderList();
      renderPacks();
      search.focus();
    } catch (reason) {
      fail(reason);
    }
  }

  button("automatic-language").onclick = () => void choose("auto");
  button("cancel-download").onclick = () => void api.cancelDownload().then(follow).catch(fail);
  button("retry-download").onclick = () => void choose(download!.language!);
  button("turn-on-dictation").onclick = () => void turnOnDictation().then(render);

  search.oninput = filter;
  const visible = () => [...rows.values()].filter(({ item }) => !item.hidden).map(({ row }) => row);
  el("section-dictation").addEventListener("keydown", (event) => {
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    const stops: HTMLElement[] = [search, ...visible()];
    const at = stops.indexOf(event.target as HTMLElement);
    if (!step || at < 0) return;
    event.preventDefault();
    stops[at + step]?.focus();
  });

  function render() {
    const { dictation, dictation_available } = draft();
    el("dictation-controls").hidden = !dictation_available;
    el("dictation-unavailable").hidden = dictation_available;
    if (!dictation_available) return;
    enabled.checked = dictation.enabled;
    renderCurrent();
  }

  async function refresh() {
    list = await api.listLanguages();
    chosen(list.model, list.language);
    renderCurrent();
    renderList();
    renderPacks();
  }

  enabled.onchange = () => { draft().dictation.enabled = enabled.checked; changed("dictation.enabled"); };

  return {
    render,
    async visit() {
      if (!draft().dictation_available || loading) return;
      loading = true;
      if (!list) text("language-count", "Loading languages…");
      try {
        await refresh();
        await follow(await api.downloadStatus());
      } catch (reason) {
        fail(reason);
      } finally {
        loading = false;
      }
    },
  };
}
