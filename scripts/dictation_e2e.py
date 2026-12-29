"""The checks of test-dictation-e2e.sh; run that instead.

usage: dictation_e2e.py APP LIB_TEST_BINARY
       dictation_e2e.py --bundled APP

--bundled tests a packaged app: the temporary HOME gets no models, so only
those shipped with APP can be used, and only the dictation checks run.
"""
import contextlib
import http.server
import json
import os
import subprocess
import sys
import threading
import time

import gi

gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf, Gio, GLib

bundled = sys.argv[1] == "--bundled"
app_binary, lib_tests = (sys.argv[2], None) if bundled else sys.argv[1:3]
scripts = os.path.dirname(os.path.abspath(__file__))
tauri_dir = os.path.join(scripts, "..", "src-tauri")
tmp, home = os.environ["TMPDIR"], os.environ["HOME"]
assert "ghostwriter-audio." in tmp and home.startswith(tmp), "run test-dictation-e2e.sh"

ENGLISH, PERSIAN = "door", "مردم"
results = []


def check(name, ok, detail=""):
    results.append(ok)
    print(f"{'ok  ' if ok else 'FAIL'} {name} {detail}", flush=True)


def wait(condition, timeout=5.0):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if condition():
            return True
        time.sleep(0.005)
    return False


def run(*args, **kwargs):
    return subprocess.run(args, capture_output=True, text=True, timeout=30, **kwargs)


# --- Private display -------------------------------------------------------
read_fd, write_fd = os.pipe()
xvfb = subprocess.Popen(
    ["Xvfb", "-displayfd", str(write_fd), "-screen", "0", "900x600x24", "-nolisten", "tcp"],
    pass_fds=[write_fd],
    stderr=subprocess.DEVNULL,
)
os.close(write_fd)
display = ":" + os.read(read_fd, 16).decode().strip()
assert display not in (":", ":0", ":21")
os.environ.update(DISPLAY=display, GDK_BACKEND="x11", GSETTINGS_BACKEND="memory", NO_AT_BRIDGE="1")

# --- D-Bus services a desktop would provide --------------------------------
notifications, tray_items = [], []


def on_call(_conn, sender, _path, _iface, method, params, invocation):
    if method == "Notify":
        notifications.append((params[3], params[4]))
        invocation.return_value(GLib.Variant("(u)", (len(notifications),)))
    elif method == "RegisterStatusNotifierItem":
        tray_items.append((sender, params[0]))
        invocation.return_value(None)
    elif method == "GetServerInformation":
        invocation.return_value(GLib.Variant("(ssss)", ("e2e", "e2e", "1", "1.2")))
    elif method == "GetCapabilities":
        invocation.return_value(GLib.Variant("(as)", (["body"],)))
    else:
        invocation.return_value(None)


SERVICES = """<node>
<interface name="org.freedesktop.Notifications">
 <method name="Notify"><arg type="s" direction="in"/><arg type="u" direction="in"/>
  <arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/>
  <arg type="as" direction="in"/><arg type="a{sv}" direction="in"/><arg type="i" direction="in"/>
  <arg type="u" direction="out"/></method>
 <method name="GetCapabilities"><arg type="as" direction="out"/></method>
 <method name="GetServerInformation"><arg type="s" direction="out"/><arg type="s" direction="out"/>
  <arg type="s" direction="out"/><arg type="s" direction="out"/></method>
</interface>
<interface name="org.kde.StatusNotifierWatcher">
 <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
 <method name="RegisterStatusNotifierHost"><arg type="s" direction="in"/></method>
 <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
 <property name="ProtocolVersion" type="i" access="read"/>
</interface></node>"""


def on_property(_conn, _sender, _path, _iface, name):
    return GLib.Variant("i", 0) if name == "ProtocolVersion" else GLib.Variant("b", True)


bus = Gio.bus_get_sync(Gio.BusType.SESSION)
for path, interface in zip(
    ("/org/freedesktop/Notifications", "/StatusNotifierWatcher"),
    Gio.DBusNodeInfo.new_for_xml(SERVICES).interfaces,
):
    bus.register_object(path, interface, on_call, on_property, None)
    Gio.bus_own_name_on_connection(bus, interface.name, Gio.BusNameOwnerFlags.NONE, None, None)
threading.Thread(target=GLib.MainLoop().run, daemon=True).start()


def tray_has_red_dot():
    """Whether the icon a desktop would show now has the recording mark."""
    for _ in range(20):
        try:
            return read_tray_icon()
        except GLib.Error:  # The app was just replacing the file.
            time.sleep(0.05)
    return read_tray_icon()


def read_tray_icon():
    sender, path = tray_items[-1]
    icon = bus.call_sync(
        sender, path, "org.freedesktop.DBus.Properties", "Get",
        GLib.Variant("(ss)", ("org.kde.StatusNotifierItem", "IconName")),
        None, Gio.DBusCallFlags.NONE, 2000, None,
    )[0]
    folder = bus.call_sync(
        sender, path, "org.freedesktop.DBus.Properties", "Get",
        GLib.Variant("(ss)", ("org.kde.StatusNotifierItem", "IconThemePath")),
        None, Gio.DBusCallFlags.NONE, 2000, None,
    )[0]
    file = icon if icon.startswith("/") else os.path.join(folder, icon)
    pixbuf = GdkPixbuf.Pixbuf.new_from_file(file if file.endswith(".png") else file + ".png")
    x, y = pixbuf.get_width() - pixbuf.get_height() // 4, pixbuf.get_height() * 3 // 4
    at = y * pixbuf.get_rowstride() + x * pixbuf.get_n_channels()
    return tuple(pixbuf.get_pixels()[at : at + 3]) == (230, 30, 30)


# --- Helpers ---------------------------------------------------------------
def keys(*args):
    subprocess.run(["xdotool", *args], check=True)


class Target:
    """A focused window; `text()` is what it has received."""

    def __init__(self, kind, ibus=False):
        self.output = os.path.join(tmp, "target.txt")
        env = dict(os.environ, GTK_IM_MODULE="ibus" if ibus else "gtk-im-context-simple")
        self.process = subprocess.Popen(
            ["/usr/bin/python3", os.path.join(scripts, "dictation_target.py"), kind, self.output],
            env=env, stderr=subprocess.DEVNULL,
        )
        find = lambda: run("xdotool", "search", "--onlyvisible", "--name", "^dictation-target$").stdout.split()
        assert wait(find, 15), "no target window"
        time.sleep(1)
        keys("windowfocus", "--sync", find()[-1])
        time.sleep(0.3)

    def text(self):
        with open(self.output, encoding="utf-8", errors="replace") as f:
            return f.read()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.process.kill()
        self.process.wait()


class App:
    """GhostWriter with a config of its own; `log()` is its output."""

    def __init__(self, name="app", **settings):
        config = os.path.join(home, ".config", "ghostwriter")
        os.makedirs(config, exist_ok=True)
        models = os.path.join(config, "models")
        if not bundled and not os.path.exists(models):
            os.symlink(os.path.realpath(os.path.join(tauri_dir, "models")), models)
        with open(os.path.join(config, "config.json"), "w") as f:
            json.dump({
                "model": "m", "instruction_file": "/nonexistent",
                "hotkey": {"modifiers": ["ctrl"], "key": "r"},
                "proxy_url": None, "first_run": False,
                "dictation": {"enabled": True}, **settings,
            }, f)
        self.path = os.path.join(tmp, name + ".log")
        with open(self.path, "w") as log:
            # Debug level, to check that even that does not log transcripts.
            env = dict(os.environ, RUST_LOG="debug")
            self.process = subprocess.Popen([app_binary], stdout=log, stderr=log, env=env)
        assert wait(lambda: "initialized successfully" in self.log(), 20), self.log()

    def log(self):
        with open(self.path, encoding="utf-8", errors="replace") as f:
            return f.read()

    def __enter__(self):
        assert wait(lambda: "Dictation models loaded" in self.log(), 20), self.log()
        time.sleep(0.5)
        return self

    def __exit__(self, *_):
        self.process.kill()
        self.process.wait()


def play(name):
    fixture = os.path.join(tauri_dir, "tests", "fixtures", name)
    subprocess.run(["paplay", "--device=ghost_null", fixture], check=True)


@contextlib.contextmanager
def holding(app):
    """Ctrl+Space down, with the microphone open."""
    before = app.log().count("Microphone open")
    keys("keydown", "ctrl", "keydown", "space")
    assert wait(lambda: app.log().count("Microphone open") > before), app.log()
    yield


def add_microphone():
    run("pactl", "load-module", "module-remap-source", "source_name=ghost_mic", "master=ghost_null.monitor")
    run("pactl", "set-default-source", "ghost_mic")
    time.sleep(0.5)


# --- Checks ----------------------------------------------------------------
def dictation():
    with App() as app:
        for kind, clip, word, first, last in (
            ("gtk3", "en.wav", ENGLISH, "space", "ctrl"),
            ("gtk4", "fa.wav", PERSIAN, "ctrl", "space"),
            ("terminal", "en.wav", ENGLISH, "ctrl", "space"),
            ("gtk3", "fa.wav", PERSIAN, "space", "ctrl"),
        ):
            with Target(kind) as target:
                recordings = app.log().count("Microphone open")
                with holding(app):
                    marked = wait(tray_has_red_dot, 2)
                    play(clip)
                keys("keyup", first, "keyup", last)
                released = time.monotonic()
                arrived = wait(lambda: word in target.text().lower())
                delay = time.monotonic() - released
                time.sleep(1)
                text = target.text()
                name = f"{kind} {clip}, {first} released first"
                check(name, arrived, f"{delay * 1000:.0f} ms after release: {text!r}")
                check("  one recording for the whole hold", app.log().count("Microphone open") == recordings + 1)
                check("  tray icon marked, then restored", marked and not tray_has_red_dot())

        with Target("gtk3") as target:
            with holding(app):
                play("en.wav")
            keys("keyup", "space")
            time.sleep(1.5)
            check("nothing is inserted while Ctrl is still down", target.text() == "", repr(target.text()))
            keys("keyup", "ctrl")
            check("  inserted once Ctrl is up", wait(lambda: ENGLISH in target.text()))
            time.sleep(1)

            before = target.text(), len(notifications)
            keys("keydown", "ctrl", "keydown", "space", "keyup", "space", "keyup", "ctrl")
            time.sleep(1.5)
            with holding(app):
                time.sleep(0.2)
            keys("keyup", "space", "keyup", "ctrl")
            time.sleep(1)
            check("taps insert nothing and show no popup", (target.text(), len(notifications)) == before)
            with holding(app):
                time.sleep(2)
            keys("keyup", "space", "keyup", "ctrl")
            time.sleep(1.5)
            check("silence inserts nothing and shows no popup", (target.text(), len(notifications)) == before)

            run("pactl", "unload-module", "module-remap-source")
            time.sleep(0.5)
            keys("keydown", "ctrl", "keydown", "space")
            shown = wait(lambda: len(notifications) > before[1])
            keys("keyup", "space", "keyup", "ctrl")
            check("no microphone gives a notification", shown, str(notifications[before[1]:]))
            add_microphone()
            with holding(app):
                play("en.wav")
            keys("keyup", "space", "keyup", "ctrl")
            check("  and dictation works again afterwards", wait(lambda: target.text().count(ENGLISH) == 2))
            time.sleep(1)

            # No API key is configured.
            count = len(notifications)
            keys("key", "ctrl+r")
            shown = wait(lambda: len(notifications) > count)
            check("rewrite without a key still says so", shown and notifications[-1][0] == "API key missing",
                  str(notifications[count:]))

            count = len(notifications)
            second = App("second")
            try:
                taken = wait(lambda: any("ctrl+space" in body for _, body in notifications[count:]))
                check("a taken hotkey is named in a notification", taken, str(notifications[count:]))
            finally:
                second.__exit__()
        check("the transcripts are not logged", ENGLISH not in app.log().lower() and PERSIAN not in app.log())


class SlowModel(http.server.BaseHTTPRequestHandler):
    """Answers a rewrite after 3 s."""

    requests = 0

    def do_POST(self):
        SlowModel.requests += 1
        self.rfile.read(int(self.headers["Content-Length"]))
        time.sleep(3)
        body = json.dumps({"choices": [{"message": {"role": "assistant", "content": "REWRITTEN"}}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


def rewrite_and_dictation():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), SlowModel)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_port}/v1/chat/completions"
    with App(api_key="not-a-real-key", api_base_url=url) as app, Target("gtk3") as target:
        keys("type", "some text")
        with holding(app):
            keys("key", "r")
            play("en.wav")
        check("rewrite is ignored while dictating", SlowModel.requests == 0)
        keys("keyup", "space", "keyup", "ctrl")
        wait(lambda: ENGLISH in target.text())
        time.sleep(1)
        opened = app.log().count("Microphone open")
        keys("key", "ctrl+r")
        assert wait(lambda: SlowModel.requests == 1), app.log()
        keys("keydown", "ctrl", "keydown", "space")
        time.sleep(1)
        keys("keyup", "space", "keyup", "ctrl")
        check("dictation is ignored while rewriting", app.log().count("Microphone open") == opened)
        check("rewrite replaces the text", wait(lambda: target.text() == "REWRITTEN"), repr(target.text()))
    server.shutdown()


TEXTS = {
    "English": "He built a Wi-Fi doorbell, he said.",
    "Persian": "دین اصلی مردم ملداوی مسیحیت ارتودکس است.",
    "mixed": "این فایل را در GitHub بگذار، then run cargo test لطفا.",
    "punctuation": "a.b,c;d:e!f?g'h\"i(j)k-l_m/n\\o@p#q$r%s^t&u*v+w=x<y>z[1]{2}|~` ؟ ، ؛ « » … – 50٪ €",
    "ZWNJ": "می‌زنم ساحل‌های محبوب‌ترین آن‌ها می‌روم",
}


def selection(name, *args, **kwargs):
    command = ["xclip", "-selection", name, *args]
    if "-o" in args:
        return subprocess.run(command, capture_output=True, timeout=5).stdout
    # xclip stays in the background holding the selection, so no pipes to wait on.
    return subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5, **kwargs)


def insertion():
    ibus = subprocess.Popen(["ibus-daemon", "--panel=disable"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(3)
    run("ibus", "engine", "xkb:us::eng")
    check("ibus is running", run("ibus", "engine").stdout.strip() == "xkb:us::eng")

    def insert(target, text):
        before = target.text()
        env = dict(os.environ, GHOSTWRITER_E2E_DISPLAY=display, GHOSTWRITER_E2E_TEXT=text)
        process = subprocess.Popen(
            [lib_tests, "--ignored", "--exact", "insert::tests::insert_on_the_private_display"],
            env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        arrived = wait(lambda: target.text() == before + text, 3)
        return arrived, process

    for kind in ("gtk3", "gtk4", "terminal"):
        with Target(kind, ibus=True) as target:
            for name, text in TEXTS.items():
                exact = restored = 0
                for _ in range(5):
                    selection("clipboard", input=b"old clipboard")
                    selection("primary", input=b"old primary")
                    arrived, process = insert(target, text)
                    exact += arrived
                    restored += wait(lambda: selection("clipboard", "-o") == b"old clipboard"
                                     and selection("primary", "-o") == b"old primary", 1.1)
                    process.wait()
                check(f"insert {name} into {kind}", exact == 5 and restored == 5,
                      f"exact {exact}/5, clipboard and selection restored {restored}/5")
    with Target("gtk3", ibus=True) as target:
        icon = os.path.join(tauri_dir, "icons", "32x32.png")
        selection("clipboard", "-t", "image/png", "-i", icon)
        arrived, process = insert(target, "text")
        restored = wait(lambda: selection("clipboard", "-t", "image/png", "-o").startswith(b"\x89PNG"), 1.1)
        check("a copied image is restored", arrived and restored)
        process.wait()
    ibus.kill()


try:
    run("pactl", "load-module", "module-null-sink", "sink_name=ghost_null")
    run("pactl", "set-default-sink", "ghost_null")
    add_microphone()
    sources = run("pactl", "list", "short", "sources").stdout.splitlines()
    assert sources and all("ghost_" in s for s in sources), sources
    dictation()
    if not bundled:
        rewrite_and_dictation()
        insertion()
finally:
    xvfb.kill()
print(f"{sum(results)}/{len(results)} checks passed")
sys.exit(not all(results))
