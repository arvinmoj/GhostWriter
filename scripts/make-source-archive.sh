#!/bin/bash
# Packs the complete source of a release build: this repository at HEAD, every
# Rust dependency at the version in Cargo.lock (TinyASR included) and the speech
# models. GPL-3.0 requires it to be offered along with the installers.
# Run `npm run fetch-models` first. Usage: make-source-archive.sh [output dir]
set -euo pipefail

mkdir -p "${1:-.}"
OUT=$(cd "${1:-.}" && pwd)
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' src-tauri/tauri.conf.json)
NAME="GhostWriter_${VERSION}_source"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT

git archive --prefix="$NAME/" HEAD | tar -x -C "$STAGE"
mkdir -p "$STAGE/$NAME/src-tauri/models" "$STAGE/$NAME/src-tauri/.cargo"
for model in en-fa.tzf silero_vad.onnx tinylid.bin; do
    cp "src-tauri/models/$model" "$STAGE/$NAME/src-tauri/models/"
done

# The printed config makes cargo build from vendor/ instead of the network.
(cd "$STAGE/$NAME/src-tauri" && cargo vendor --locked vendor >.cargo/config.toml)
test -f "$STAGE/$NAME/src-tauri/vendor/tinyasr/Cargo.toml"

tar -czf "$OUT/$NAME.tar.gz" -C "$STAGE" "$NAME"
echo "$OUT/$NAME.tar.gz"
