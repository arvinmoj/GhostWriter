import type { Hotkey } from "./api.ts";
import type { Page } from "./page.ts";

const modifiers = (event: KeyboardEvent) => [
  event.ctrlKey && "ctrl", event.altKey && "alt", event.shiftKey && "shift", event.metaKey && "super",
].filter((value): value is string => !!value);
const modifierKey = /^(Alt|Control|Shift|Meta)(Left|Right)$/;
const supported = /^(Backquote|Backslash|BracketLeft|BracketRight|Pause|Comma|Equal|Minus|Period|Quote|Semicolon|Slash|Backspace|CapsLock|Enter|Space|Tab|Delete|End|Home|Insert|PageDown|PageUp|PrintScreen|ScrollLock|Arrow(Down|Left|Right|Up)|NumLock|Numpad([0-9]|Add|Decimal|Divide|Enter|Equal|Multiply|Subtract)|F([1-9]|1\d|2[0-4])|AudioVolume(Down|Up|Mute)|Media(Play|Pause|PlayPause|Stop|TrackNext|TrackPrevious))$/;

function shortcutKey(code: string) {
  if (/^(Key[A-Z]|Digit[0-9])$/.test(code)) return code.slice(-1).toLowerCase();
  return supported.test(code) ? code.toLowerCase() : undefined;
}

function format({ modifiers, key }: Hotkey) {
  const names: Record<string, string> = { ctrl: "Ctrl", alt: "Alt", shift: "Shift", super: "Super", cmd: "Cmd", space: "Space" };
  return [...modifiers, key].map((part) => names[part.toLowerCase()] ?? (part.length === 1 ? part.toUpperCase() : part)).join(" + ");
}

export function bindHotkeys({ win, api, button, text, draft, changed, action }: Page) {
  let stop: (() => void) | undefined;
  const cancel = button("cancel-recording");
  cancel.onclick = () => stop?.();
  function render() {
    text("rewrite-shortcut", format(draft().hotkey));
    text("dictation-shortcut", format(draft().dictation.hotkey));
  }

  function record(kind: "rewrite" | "dictation") {
    const trigger = button(`record-${kind}`);
    void action(async () => {
      let finish!: (value?: Hotkey) => void;
      let ended = false;
      let ready = false;
      let deadline = Infinity;
      let timer: number | undefined;
      let pending: Promise<void> | undefined;
      let failure: unknown;
      let candidate: Hotkey | undefined;
      const held = new Set<string>();
      const result = new Promise<Hotkey | undefined>((resolve) => { finish = resolve; });
      function end(value?: Hotkey) {
        if (ended) return;
        ended = true;
        win.clearTimeout(timer);
        finish(value);
      }
      const abort = () => end();
      stop = abort;
      function consume(event: KeyboardEvent) {
        event.preventDefault();
        event.stopImmediatePropagation();
      }
      function down(event: KeyboardEvent) {
        consume(event);
        if (ended) return;
        if (event.code === "Escape" || event.key === "Escape") return abort();
        if (!ready || event.repeat) return;
        if (Date.now() >= deadline) return abort();
        held.add(event.code);
        if (candidate || modifierKey.test(event.code)) return;
        const mods = modifiers(event);
        const key = shortcutKey(event.code);
        if (!key || !mods.length || event.getModifierState("AltGraph")) {
          text("action-status", "Use a supported key with Ctrl, Alt, Shift, or the system modifier. Escape cancels.");
          return;
        }
        candidate = { modifiers: mods, key };
        text("action-status", "Release all keys to finish recording.");
      }
      function up(event: KeyboardEvent) {
        consume(event);
        held.delete(event.code);
        if (candidate && !held.size && !modifiers(event).length) end(candidate);
      }
      function renew() {
        if (ended) return;
        const started = Date.now();
        if (started >= deadline) return abort();
        pending = api.suspendHotkeys().then(({ lease_ms }) => {
          if (ended) return;
          deadline = lease_ms ? started + lease_ms : Infinity;
          if (!ready) {
            ready = true;
            text("action-status", "Press a shortcut now. Escape cancels.");
          }
          if (lease_ms) timer = win.setTimeout(renew, Math.max(0, started + lease_ms / 3 - Date.now()));
        }).catch((reason) => { failure = reason; abort(); });
      }

      win.addEventListener("keydown", down, true);
      win.addEventListener("keyup", up, true);
      win.addEventListener("blur", abort);
      win.addEventListener("pagehide", abort);
      cancel.hidden = false;
      cancel.focus();
      text("action-status", "Pausing global shortcuts…");
      renew();
      try {
        const recorded = await result;
        await pending; // Never let an in-flight renewal arrive after the resume.
        if (recorded) {
          if (kind === "rewrite") draft().hotkey = recorded;
          else draft().dictation.hotkey = recorded;
          render();
          changed(kind === "rewrite" ? "hotkey" : "dictation.hotkey");
        }
        await api.resumeHotkeys();
        if (failure) throw failure;
        text("action-status", recorded ? "Shortcut recorded. Save settings to apply it." : "Recording cancelled.");
      } finally {
        stop = undefined;
        cancel.hidden = true;
        win.removeEventListener("keydown", down, true);
        win.removeEventListener("keyup", up, true);
        win.removeEventListener("blur", abort);
        win.removeEventListener("pagehide", abort);
      }
    }).then(() => { if (!trigger.closest("[hidden]")) trigger.focus(); });
  }
  button("record-rewrite").onclick = () => record("rewrite");
  button("record-dictation").onclick = () => record("dictation");
  return { render, cancel: () => stop?.(), recording: () => stop !== undefined };
}
