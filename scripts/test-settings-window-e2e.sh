#!/bin/bash
# The settings window in the real app (Linux): the tray menu, focus, closing,
# reopening, hotkeys and Quit, with screenshots. Everything is private: an Xvfb
# display, a D-Bus session and a temporary HOME. It never touches the desktop's
# display, bus, clipboard or config.
#
# Needs Xvfb, xfwm4, xfconfd, xdotool, xprop, xclip, ffmpeg and python3-gi, and the
# default-feature app built with `npm run tauri build -- --debug --no-bundle`.
# Build it after `cargo test --no-default-features`, which can replace the binary.
# Screenshots go to $SHOTS (default: $TMPDIR/ghostwriter-settings-shots).
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)

if [ "${1:-}" != "--inside" ]; then
    app=${APP:-$repo/src-tauri/target/debug/ghostwriter}
    shots=${SHOTS:-${TMPDIR:-/tmp}/ghostwriter-settings-shots}
    mkdir -p "$shots"
    tmp=$(mktemp -d "${TMPDIR:-/tmp}/ghostwriter-window.XXXXXX")
    trap 'rm -rf "$tmp"' EXIT
    mkdir -m 700 "$tmp/run"
    mkdir -p "$tmp/home"
    # A bus that starts no desktop services, such as portals, on demand.
    cat >"$tmp/bus.conf" <<EOF
<busconfig>
  <type>session</type>
  <listen>unix:dir=$tmp/run</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
EOF
    env -i PATH="$PATH" TMPDIR="$tmp" HOME="$tmp/home" XDG_RUNTIME_DIR="$tmp/run" \
        XDG_CURRENT_DESKTOP=XFCE GIO_USE_VFS=local GVFS_DISABLE_FUSE=1 RUST_LOG=info \
        dbus-run-session --config-file="$tmp/bus.conf" -- "$0" --inside "$app" "$shots"
    exit
fi

app=$2
shots=$3
pids=()
trap 'kill "${pids[@]}" 2>/dev/null || true' EXIT

Xvfb -displayfd 3 -screen 0 1100x800x24 -nolisten tcp 3>"$TMPDIR/display" 2>"$TMPDIR/xvfb.log" &
pids+=($!)
for _ in $(seq 100); do
    [ -s "$TMPDIR/display" ] && break
    sleep 0.1
done
DISPLAY=:$(cat "$TMPDIR/display")
export DISPLAY GDK_BACKEND=x11 GSETTINGS_BACKEND=memory NO_AT_BRIDGE=1 \
    WEBKIT_DISABLE_DMABUF_RENDERER=1 LIBGL_ALWAYS_SOFTWARE=1

"$(find /usr/lib -name xfconfd -type f | head -n 1)" >"$TMPDIR/xfconfd.log" 2>&1 &
pids+=($!)
sleep 1
xfwm4 --compositor=off >"$TMPDIR/xfwm4.log" 2>&1 &
pids+=($!)
sleep 2

/usr/bin/python3 "$(dirname "$0")/settings-window-e2e.py" "$app" "$shots"
