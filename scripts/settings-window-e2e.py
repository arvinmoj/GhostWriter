"""Drives the real app; run only through test-settings-window-e2e.sh.

It plays the tray host, so it clicks the menu over D-Bus as a panel does.
"""

import ctypes
import json
import os
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from gi.repository import Gio, GLib

APP, SHOTS = sys.argv[1], sys.argv[2]
HOME = os.environ["HOME"]
CONFIG = os.path.join(HOME, ".config", "ghostwriter", "config.json")
LOG = os.path.join(os.environ["TMPDIR"], "app.log")
TITLE = "^GhostWriter Settings$"

WATCHER_XML = """
<node><interface name="org.kde.StatusNotifierWatcher">
  <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
  <method name="RegisterStatusNotifierHost"><arg type="s" direction="in"/></method>
  <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
  <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
  <property name="ProtocolVersion" type="i" access="read"/>
  <signal name="StatusNotifierHostRegistered"/>
</interface></node>
"""

failures = []
items = []


def check(name, ok):
    print(("ok   " if ok else "FAIL ") + name, flush=True)
    if not ok:
        failures.append(name)


def wait(condition, seconds=20):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if condition():
            return True
        time.sleep(0.1)
    return bool(condition())


def run(*args):
    return subprocess.run(args, capture_output=True, text=True).stdout.strip()


def windows():
    return run("xdotool", "search", "--onlyvisible", "--name", TITLE).split()


def active():
    return run("xdotool", "getactivewindow")


def log():
    with open(LOG, encoding="utf-8", errors="replace") as f:
        return f.read()


def shot(name):
    time.sleep(1.0)
    size = "1100x800"
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-f", "x11grab", "-video_size", size,
         "-i", os.environ["DISPLAY"], "-frames:v", "1", os.path.join(SHOTS, name)],
        check=True,
    )


def key(*keys):
    for k in keys:
        subprocess.run(["xdotool", "key", k], check=True)
        time.sleep(0.2)


class ClientMessage(ctypes.Structure):
    _fields_ = [
        ("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("send_event", ctypes.c_int),
        ("display", ctypes.c_void_p), ("window", ctypes.c_ulong),
        ("message_type", ctypes.c_ulong), ("format", ctypes.c_int),
        ("data", ctypes.c_long * 5), ("pad", ctypes.c_long * 12),
    ]


def close(window):
    """What a title bar's close button does: ask the window manager to close."""
    x = ctypes.CDLL("libX11.so.6")
    x.XOpenDisplay.restype = ctypes.c_void_p
    x.XInternAtom.restype = ctypes.c_ulong
    x.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
    x.XDefaultRootWindow.restype = ctypes.c_ulong
    x.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    x.XSendEvent.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int,
                             ctypes.c_long, ctypes.c_void_p]
    x.XCloseDisplay.argtypes = [ctypes.c_void_p]
    display = x.XOpenDisplay(None)
    event = ClientMessage(type=33, format=32, window=int(window),
                          message_type=x.XInternAtom(display, b"_NET_CLOSE_WINDOW", 0))
    event.data[1] = 2
    mask = (1 << 19) | (1 << 20)  # substructure notify and redirect
    x.XSendEvent(display, x.XDefaultRootWindow(display), 0, mask, ctypes.byref(event))
    x.XCloseDisplay(display)


def call(bus, name, path, interface, method, args):
    return bus.call_sync(name, path, interface, method, args, None,
                         Gio.DBusCallFlags.NONE, 10000, None).unpack()


def menu_entries(bus):
    name, path = items[-1]
    menu = call(bus, name, path, "org.freedesktop.DBus.Properties", "Get",
                GLib.Variant("(ss)", ("org.kde.StatusNotifierItem", "Menu")))[0]
    layout = call(bus, name, menu, "com.canonical.dbusmenu", "GetLayout",
                  GLib.Variant("(iias)", (0, -1, [])))[1]
    return menu, [(c[0], c[1].get("label", "")) for c in layout[2]]


def choose(bus, label):
    menu, entries = menu_entries(bus)
    ids = [i for i, text in entries if text == label]
    if not ids:
        return False
    call(bus, items[-1][0], menu, "com.canonical.dbusmenu", "Event",
         GLib.Variant("(isvu)", (ids[0], "clicked", GLib.Variant("s", ""), 0)))
    return True


def start_app(log_file):
    # Verify the system opener receives the path without starting a file manager.
    bin_dir = Path(os.environ["TMPDIR"]) / "mock-bin"
    bin_dir.mkdir(exist_ok=True)
    opener = bin_dir / "xdg-open"
    opener.write_text('#!/bin/sh\nprintf "%s" "$1" > "$TMPDIR/opened-folder"\n', encoding="utf-8")
    opener.chmod(0o700)
    env = {**os.environ, "PATH": f"{bin_dir}:{os.environ['PATH']}"}
    return subprocess.Popen([APP], stdout=log_file, stderr=subprocess.STDOUT, env=env)


# Coordinates are for the isolated 1100x800 screen with the window moved and
# sized as below. The mocked DOM tests cover the same actions without layout.
def click(x, y):
    subprocess.run(["xdotool", "mousemove", str(x), str(y), "click", "1"], check=True)
    time.sleep(0.3)


def replace(x, y, value):
    click(x, y)
    key("ctrl+a")
    subprocess.run(["xclip", "-selection", "clipboard", "-in"], input=value.encode(),
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
    key("ctrl+v")


def config():
    return json.loads(Path(CONFIG).read_text(encoding="utf-8")) if Path(CONFIG).exists() else {}


def edit_sections():
    requests = []
    w = windows()[0]
    run("xdotool", "windowmove", w, "20", "30", "windowsize", w, "1040", "720")
    time.sleep(2)

    def save():
        click(984, 751)
        # A config write can be observable before the IPC returns and re-enables controls.
        time.sleep(1)

    class MockProvider(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_POST(self):
            requests.append((self.path, self.headers.get("Authorization")))
            self.rfile.read(int(self.headers["Content-Length"]))
            body = b'{"choices":[{"message":{"content":"ok"}}]}'
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    with ThreadingHTTPServer(("127.0.0.1", 0), MockProvider) as server:
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        try:
            base_url = f"http://127.0.0.1:{server.server_port}/chat/completions"
            click(837, 168)  # Add profile
            replace(378, 299, "Local service")
            replace(550, 382, "fixture-model")
            replace(550, 458, base_url)
            click(291, 217)  # Use for rewriting
            save()
            shot("7-provider-profile.png")
            if not wait(lambda: config().get("api_base_url") == base_url and config().get("model") == "fixture-model", 8):
                raise RuntimeError("The local provider was not activated; refusing the connection test")
            check("Providers saves and activates the local profile", True)
            replace(550, 558, "mock-only")  # fixture, not a user key
            click(255, 627)  # Save key
            check("a key is stored without putting plaintext in config", wait(lambda: bool(config().get("api_key_encrypted")), 8) and "mock-only" not in Path(CONFIG).read_text())
            click(484, 627)  # Test connection
            check("one Test connection request reached the local mock with the saved key", wait(lambda: requests, 8) and requests == [("/chat/completions", "Bearer mock-only")])
            shot("7-provider-saved.png")
            click(365, 627)  # Remove key
            time.sleep(1)
            shot("7-confirm-remove-key.png")
            check("Remove key asks first", bool(config().get("api_key_encrypted")))
            key("Tab", "Return")  # From Cancel to the button that removes it
            check("and removes the key once confirmed", wait(lambda: config().get("api_key_encrypted") == "", 8))
        finally:
            server.shutdown()
            worker.join()

    click(100, 133)  # Rewrite
    time.sleep(0.5)
    replace(550, 613, "e2e-persian")
    click(259, 657)  # Create file
    instruction = "لطفاً متن را بازنویسی کن."
    replace(550, 427, instruction)
    click(280, 538)  # Save instruction
    path = Path(CONFIG).parent / "instructions" / "e2e-persian.md"
    check("the Persian instruction is saved unchanged", wait(lambda: path.exists() and path.read_text(encoding="utf-8") == instruction, 8))
    click(283, 284)  # Use for rewriting
    check("Rewrite changes the selected instruction", wait(lambda: config().get("instruction_file") == str(path), 8))
    shot("8-persian-instruction.png")

    before = log().count("[STEP 1]")
    click(493, 133)  # Record shortcut
    key("ctrl+r")
    check("the existing rewrite shortcut is suppressed while recording", log().count("[STEP 1]") == before)
    click(493, 133)
    key("Escape")
    shot("8-recording-cancelled.png")
    click(493, 133)
    key("ctrl+j")
    save()
    check("the rewrite shortcut saves without restart", wait(lambda: config().get("hotkey", {}).get("key") == "j", 8))

    local = Path(CONFIG).parent / "models"
    local.mkdir(exist_ok=True)
    bundled = Path(APP).parent / "models"
    for source, dest in (("en-fa.tzf", "local-e2e.tzf"), ("tinylid.bin", "tinylid.bin"), ("silero_vad.onnx", "silero_vad.onnx")):
        (local / dest).symlink_to(bundled / source)
    click(100, 179)  # Dictation
    time.sleep(1.5)
    click(100, 179)  # Also works when a slower preceding save held navigation briefly.
    time.sleep(1.5)
    def scroll(button):  # 4 is up, 5 is down; far enough to reach either end
        subprocess.run(["xdotool", "mousemove", "600", "500", "click", "--repeat", "200", "--delay", "10", button], check=True)
        time.sleep(1)

    scroll("5")
    shot("9-own-packs.png")
    click(332, 673)  # Use Persian from local-e2e
    check("choosing from a hand-added pack applies without Save",
          wait(lambda: config().get("dictation", {}).get("model") == "local-e2e" and config()["dictation"]["language"] == "fa", 8))
    scroll("4")
    click(221, 127)  # Enable offline dictation
    click(539, 164)  # Record shortcut
    key("alt+j")
    save()
    check("Dictation saves enable, model pack, language and shortcut", wait(lambda: config().get("dictation", {}).get("enabled") and config()["dictation"]["model"] == "local-e2e" and config()["dictation"]["language"] == "fa" and config()["dictation"]["hotkey"]["key"] == "j", 8))
    shot("9-dictation-settings.png")

    click(100, 224)  # Advanced
    click(290, 326)  # Open config folder
    opened = Path(os.environ["TMPDIR"]) / "opened-folder"
    check("Advanced passes only the config path to the system opener", wait(lambda: opened.exists() and opened.read_text() == str(Path(CONFIG).parent), 8))
    replace(550, 161, "not-a-url")
    original = Path(CONFIG).read_bytes()
    save()
    check("a rejected proxy save does not write the file", Path(CONFIG).read_bytes() == original)
    shot("10-invalid-proxy.png")
    close(windows()[0])
    shot("11-unsaved-close.png")
    key("Escape")
    check("cancelling native close keeps the settings window", bool(windows()))
    if not windows():
        raise RuntimeError("The settings window closed before the draft could be corrected")
    replace(550, 161, "socks5://127.0.0.1:19090")
    save()
    check("Advanced saves the corrected proxy", wait(lambda: config().get("proxy_url") == "socks5://127.0.0.1:19090", 8))


def scenario(bus):
    os.makedirs(os.path.dirname(CONFIG), exist_ok=True)
    log_file = open(LOG, "w")
    app = start_app(log_file)
    try:
        check("the tray registers", wait(lambda: items))
        check("startup finishes", wait(lambda: "initialized successfully" in log()))
        time.sleep(1)
        labels = [text for _, text in menu_entries(bus)[1]]
        print("     menu:", labels)
        check("no window at startup", not windows())

        check("the menu has Settings…", choose(bus, "Settings…"))
        check("it opens one window", wait(lambda: len(windows()) == 1))
        if not windows():
            return
        first = windows()[0]
        check("the window has focus", wait(lambda: active() == first))
        time.sleep(2)
        shot("1-open-light.png")

        other = subprocess.Popen(["xlogo", "-geometry", "300x300+0+0"])
        check("another app takes focus", wait(lambda: active() not in ("", first)))
        choose(bus, "Settings…")
        check("choosing again focuses the same window",
              wait(lambda: active() == first) and windows() == [first])
        other.terminate()
        other.wait()

        key("Tab")
        shot("2-keyboard-focus.png")
        key("Tab", "space")
        shot("3-keyboard-second-section.png")

        subprocess.run(["xdotool", "windowsize", first, "300", "200"], check=True)
        time.sleep(1)
        geometry = run("xdotool", "getwindowgeometry", first)
        check("the window cannot shrink below 560x420", "560x420" in geometry)
        shot("4-minimum-size.png")

        close(first)
        check("closing removes the window", wait(lambda: not windows()))
        time.sleep(1)
        check("the app keeps running", app.poll() is None)
        check("the tray stays", choose(bus, "no such entry") is False and bool(menu_entries(bus)[1]))
        before = log().count("[STEP 1]")
        key("ctrl+r")
        check("the rewrite hotkey still works", wait(lambda: log().count("[STEP 1]") > before))
        time.sleep(3)

        choose(bus, "Settings…")
        check("it opens again", wait(lambda: len(windows()) == 1))
        edit_sections()
        close(windows()[0])
        check("and closes again", wait(lambda: not windows()))

        choose(bus, "Settings…")
        wait(lambda: len(windows()) == 1)
        time.sleep(2)
        pages = [line.split()[0] for line in run("ps", "--ppid", str(app.pid), "-o", "pid=,comm=").splitlines()
                 if "WebKitWebPro" in line]
        for pid in pages:
            os.kill(int(pid), 9)
        time.sleep(1)
        close(windows()[0])
        check("a window whose page crashed can be closed", bool(pages) and wait(lambda: not windows(), 8))

        broken = "{ not json"
        with open(CONFIG, "w") as f:
            f.write(broken)
        choose(bus, "Settings…")
        check("it opens with a broken config", wait(lambda: len(windows()) == 1))
        time.sleep(2)
        shot("5-unreadable-config.png")
        with open(CONFIG) as f:
            check("the broken config is left as it was", f.read() == broken)

        choose(bus, "Quit GhostWriter")
        check("Quit exits, with the window open", wait(lambda: app.poll() is not None))
        check("with status 0", app.poll() == 0)

        os.remove(CONFIG)
        ini = os.path.join(HOME, ".config", "gtk-3.0")
        os.makedirs(ini, exist_ok=True)
        with open(os.path.join(ini, "settings.ini"), "w") as f:
            f.write("[Settings]\ngtk-application-prefer-dark-theme=1\ngtk-theme-name=Adwaita-dark\n")
        items.clear()
        app = start_app(log_file)
        check("a second start registers the tray", wait(lambda: items))
        time.sleep(2)
        choose(bus, "Settings…")
        check("the window opens in dark mode", wait(lambda: len(windows()) == 1))
        time.sleep(2)
        shot("6-open-dark.png")
        # Where the page is, to tell it apart from the window manager's frame.
        print("     " + run("xdotool", "getwindowgeometry", windows()[0]).replace("\n", ";"))
        close(windows()[0])
        wait(lambda: not windows())
        choose(bus, "Quit GhostWriter")
        check("Quit exits, with the window closed", wait(lambda: app.poll() is not None))
    finally:
        if app.poll() is None:
            app.kill()


def main():
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    node = Gio.DBusNodeInfo.new_for_xml(WATCHER_XML)
    loop = GLib.MainLoop()

    def on_call(_bus, sender, _path, _iface, method, params, invocation):
        if method == "RegisterStatusNotifierItem":
            service = params.unpack()[0]
            if service.startswith("/"):
                items.append((sender, service))
            else:
                items.append((service, "/StatusNotifierItem"))
        invocation.return_value(None)

    def on_get(_bus, _sender, _path, _iface, name):
        return {
            "RegisteredStatusNotifierItems": GLib.Variant("as", []),
            "IsStatusNotifierHostRegistered": GLib.Variant("b", True),
            "ProtocolVersion": GLib.Variant("i", 0),
        }[name]

    bus.register_object("/StatusNotifierWatcher", node.interfaces[0], on_call, on_get, None)

    def owned(*_):
        def work():
            try:
                scenario(bus)
            except Exception as e:  # report, then stop the loop
                check(f"the scenario finished ({e!r})", False)
            finally:
                loop.quit()

        threading.Thread(target=work, daemon=True).start()

    Gio.bus_own_name_on_connection(bus, "org.kde.StatusNotifierWatcher",
                                   Gio.BusNameOwnerFlags.NONE, owned, None)
    loop.run()
    with open(os.path.join(SHOTS, "app.log"), "w") as f:
        f.write(log())
    print(f"{len(failures)} failed; screenshots and app.log in {SHOTS}")
    sys.exit(1 if failures else 0)


main()
