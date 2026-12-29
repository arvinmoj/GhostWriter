#!/bin/bash
# Runs a command on a PRIVATE PipeWire server (Linux).
#
# The server lives in a temporary runtime directory, loads no hardware monitors
# and starts without any device, so it cannot open a real microphone or change
# the desktop's default devices. HOME is temporary too and DISPLAY is unset.
# Needs pipewire, pipewire-pulse, wireplumber 0.4 and dbus-run-session.
set -euo pipefail

self=$(cd "$(dirname "$0")" && pwd)/$(basename "$0")

if [ "$1" != "--inside" ]; then
    tmp=$(mktemp -d "${TMPDIR:-/tmp}/ghostwriter-audio.XXXXXX")
    trap 'rm -rf "$tmp"' EXIT
    mkdir -m 700 "$tmp/run"
    mkdir -p "$tmp/home" "$tmp/config/wireplumber/main.lua.d" "$tmp/config/wireplumber/bluetooth.lua.d"
    # Desktop sessions have this; pipewire-pulse rejects native clients without it.
    mkdir -p "$tmp/home/.config/pulse"
    head -c 256 /dev/urandom >"$tmp/home/.config/pulse/cookie"
    # Same-named empty files override the system ones that enable hardware.
    for monitor in 30-alsa-monitor 30-v4l2-monitor 30-libcamera-monitor 50-alsa-config \
        50-v4l2-config 50-libcamera-config; do
        : >"$tmp/config/wireplumber/main.lua.d/$monitor.lua"
    done
    printf 'load_module("metadata")\ndefault_access.enable()\ndevice_defaults.enable()\nstream_defaults.enable()\n' \
        >"$tmp/config/wireplumber/main.lua.d/90-enable-all.lua"
    : >"$tmp/config/wireplumber/bluetooth.lua.d/90-enable-all.lua"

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
        XDG_CONFIG_HOME="$tmp/config" XDG_STATE_HOME="$tmp/home/state" \
        GIO_USE_VFS=local GVFS_DISABLE_FUSE=1 RUST_LOG=info \
        dbus-run-session --config-file="$tmp/bus.conf" -- "$self" --inside "$@"
    exit
fi

shift
pids=()
trap 'kill "${pids[@]}" 2>/dev/null || true' EXIT
for daemon in pipewire wireplumber pipewire-pulse; do
    "$daemon" >"$TMPDIR/$daemon.log" 2>&1 &
    pids+=($!)
    sleep 1
done
"$@"
