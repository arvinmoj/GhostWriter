#!/usr/bin/python3
"""A window to dictate into: writes the text it receives to a file.

usage: dictation_target.py gtk3|gtk4|terminal OUTPUT

Only for a private X display (see test-dictation-e2e.sh). The window is titled
"dictation-target". For the terminal, OUTPUT holds the bytes the program inside
received.
"""
import sys

import gi

kind, output = sys.argv[1:3]


def save(text):
    with open(output, "w", encoding="utf-8") as f:
        f.write(text)


save("")

if kind == "gtk4":
    gi.require_version("Gtk", "4.0")
    from gi.repository import GLib, Gtk

    window = Gtk.Window(title="dictation-target", default_width=600, default_height=300)
    view = Gtk.TextView()
    window.set_child(view)
    window.present()
else:
    gi.require_version("Gtk", "3.0")
    from gi.repository import GLib, Gtk

    window = Gtk.Window(title="dictation-target", default_width=600, default_height=300)
    if kind == "gtk3":
        view = Gtk.TextView()
    else:
        gi.require_version("Vte", "2.91")
        from gi.repository import Vte

        view = Vte.Terminal()
        # Raw mode, so that bytes arrive without waiting for Enter and control
        # characters are recorded instead of acted on.
        view.spawn_async(
            Vte.PtyFlags.DEFAULT,
            None,
            ["/bin/sh", "-c", 'stty raw -echo; exec cat >"$0"', output],
            None,
            GLib.SpawnFlags.DEFAULT,
            None,
            None,
            -1,
            None,
            None,
        )
    window.add(view)
    window.show_all()

if kind != "terminal":
    buffer = view.get_buffer()
    buffer.connect(
        "changed",
        lambda b: save(b.get_text(b.get_start_iter(), b.get_end_iter(), True)),
    )
view.grab_focus()
GLib.MainLoop().run()
