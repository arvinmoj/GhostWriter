#!/bin/bash
# End-to-end microphone test on a private PipeWire server (see
# private-audio.sh). Also needs pactl, paplay and `npm run fetch-models`.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo/src-tauri"

if [ "${1:-}" != "--inside" ]; then
    # Build with the real environment, then run the binary in the private one.
    binary=$(cargo test --test audio_e2e --no-run 2>&1 | tee /dev/stderr |
        sed -n 's/.*Executable .*(\(.*\))$/\1/p')
    "$repo/scripts/private-audio.sh" "$repo/scripts/test-audio-e2e.sh" --inside "$binary"
    exit
fi

binary=$2
run() {
    echo "== $1"
    GHOSTWRITER_AUDIO_E2E="$XDG_RUNTIME_DIR" timeout 40 "$binary" --ignored --exact "$1" --nocapture --test-threads=1
}

# No source exists yet.
run without_a_microphone

pactl load-module module-null-sink sink_name=ghost_null >/dev/null
pactl set-default-sink ghost_null
# A virtual microphone that hears what is played into the null sink.
pactl load-module module-remap-source source_name=ghost_mic master=ghost_null.monitor >/dev/null
pactl set-default-source ghost_mic
if pactl list short sources | grep -v "ghost_null\|ghost_mic"; then
    echo "unexpected capture device in the private server" >&2
    exit 1
fi
run speech_played_into_the_null_sink_is_transcribed
run releasing_at_once_keeps_the_latest_audio
run repeated_recordings_do_not_accumulate_threads_or_files
run unplugging_during_a_recording
