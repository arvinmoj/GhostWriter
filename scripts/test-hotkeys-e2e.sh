#!/bin/bash
# Real global hotkeys on a private X display and a private PipeWire server
# (Linux): registration, key presses, live changes and rollback. It never
# touches the desktop's display, clipboard, microphone or config.
#
# Needs what private-audio.sh needs, Xvfb, xdotool, pactl and
# `npm run fetch-models`. Run `npm run build` first.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)

if [ "${1:-}" != "--inside" ]; then
    cd "$repo/src-tauri"
    # Build with the real environment, then run the binary in the private one.
    binary=$(cargo test --test hotkeys_e2e --no-run 2>&1 | tee /dev/stderr |
        sed -n 's/.*Executable .*(\(.*\))$/\1/p')
    "$repo/scripts/private-audio.sh" "$repo/scripts/test-hotkeys-e2e.sh" --inside "$PWD/$binary"
    exit
fi

binary=$2
pactl load-module module-null-sink sink_name=ghost_null >/dev/null
pactl set-default-sink ghost_null
pactl load-module module-remap-source source_name=ghost_mic master=ghost_null.monitor >/dev/null
pactl set-default-source ghost_mic

Xvfb -displayfd 3 -screen 0 900x600x24 -nolisten tcp 3>"$TMPDIR/display" 2>"$TMPDIR/xvfb.log" &
xvfb=$!
trap 'kill "$xvfb" 2>/dev/null || true' EXIT
for _ in $(seq 100); do
    [ -s "$TMPDIR/display" ] && break
    sleep 0.1
done
DISPLAY=:$(cat "$TMPDIR/display")
export DISPLAY GDK_BACKEND=x11 GSETTINGS_BACKEND=memory NO_AT_BRIDGE=1
GHOSTWRITER_HOTKEY_E2E="$XDG_RUNTIME_DIR" timeout 180 "$binary"
