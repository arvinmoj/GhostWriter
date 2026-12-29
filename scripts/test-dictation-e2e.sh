#!/bin/bash
# End-to-end dictation test on a private X display and a private PipeWire
# server (Linux): real key events, real capture, real insertion. It never
# touches the desktop's display, clipboard, microphone or config.
#
# Needs what private-audio.sh needs, Xvfb, xdotool, xclip, ibus, python3-gi with
# GTK 3, GTK 4 and VTE, and `npm run fetch-models`.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo/src-tauri"
cargo build
tests=$(cargo test --lib --no-run 2>&1 | tee /dev/stderr |
    sed -n 's/.*Executable .*(\(.*\))$/\1/p')
"$repo/scripts/private-audio.sh" /usr/bin/python3 "$repo/scripts/dictation_e2e.py" \
    "$PWD/target/debug/ghostwriter" "$PWD/$tests"
