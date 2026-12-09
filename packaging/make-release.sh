#!/usr/bin/env bash
# Build the standalone TOKSIM releases (no Steam, no Nix needed):
#   dist/toksim-<version>-linux-x86_64.tar.gz   (glibc 2.28 or newer)
#   dist/toksim-<version>-windows-x86_64.zip
# Each bundle carries the Piper speech engine and one British English voice so
# the plant announcer works out of the box.
#
# Needs: cargo-zigbuild + ziglang (Linux build against an old glibc), the
# x86_64-pc-windows-gnu target with mingw-w64, curl, zip.
# Usage: packaging/make-release.sh [download-cache-dir]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="${1:-$ROOT/target/release-downloads}"
VERSION="$(grep -m1 '^version' "$ROOT/Cargo.toml" | cut -d'"' -f2)"
PIPER_TAG="2023.11.14-2"
VOICE="en_GB-northern_english_male-medium"
VOICE_URL="https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/en/en_GB/northern_english_male/medium"
DIST="$ROOT/dist"
STAGE="$ROOT/target/release-stage"

mkdir -p "$CACHE" "$DIST"
fetch() { [ -s "$CACHE/$2" ] || curl -sSL --fail -o "$CACHE/$2" "$1"; }
fetch "https://github.com/rhasspy/piper/releases/download/$PIPER_TAG/piper_linux_x86_64.tar.gz" piper_linux_x86_64.tar.gz
fetch "https://github.com/rhasspy/piper/releases/download/$PIPER_TAG/piper_windows_amd64.zip" piper_windows_amd64.zip
fetch "$VOICE_URL/$VOICE.onnx" "$VOICE.onnx"
fetch "$VOICE_URL/$VOICE.onnx.json" "$VOICE.onnx.json"

echo "== building TOKSIM $VERSION"
(cd "$ROOT" && RUSTFLAGS="-C link-arg=-Wl,--allow-shlib-undefined" cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.28 -p toksim)
(cd "$ROOT" && cargo build --release --target x86_64-pc-windows-gnu -p toksim)

common() {
    local dir="$1" os="$2"
    mkdir -p "$dir/voices" "$dir/licenses"
    cp "$CACHE/$VOICE.onnx" "$CACHE/$VOICE.onnx.json" "$dir/voices/"
    cp "$ROOT"/packaging/licenses/* "$dir/licenses/"
    sed -e "s/@VERSION@/$VERSION/g" -e "s/@OS@/$os/g" "$ROOT/packaging/README-release.txt" > "$dir/README.txt"
    cp "$ROOT/packaging/CREDITS.txt" "$dir/CREDITS.txt"
    cp "$ROOT/README.md" "$dir/MANUAL.md"
}

echo "== Linux bundle"
L="toksim-$VERSION-linux-x86_64"
rm -rf "${STAGE:?}/$L" && mkdir -p "$STAGE/$L"
cp "$ROOT/target/x86_64-unknown-linux-gnu/release/toksim" "$STAGE/$L/"
tar -xzf "$CACHE/piper_linux_x86_64.tar.gz" -C "$STAGE/$L"
cp "$ROOT/share/toksim.desktop" "$STAGE/$L/" 2>/dev/null || true
common "$STAGE/$L" Linux
tar -C "$STAGE" -czf "$DIST/$L.tar.gz" "$L"

echo "== Windows bundle"
W="toksim-$VERSION-windows-x86_64"
rm -rf "${STAGE:?}/$W" && mkdir -p "$STAGE/$W"
cp "$ROOT/target/x86_64-pc-windows-gnu/release/toksim.exe" "$STAGE/$W/"
(cd "$STAGE/$W" && unzip -q "$CACHE/piper_windows_amd64.zip")
common "$STAGE/$W" Windows
# Windows line endings for the text files
for f in "$STAGE/$W/README.txt" "$STAGE/$W/CREDITS.txt" "$STAGE/$W/MANUAL.md"; do sed -i 's/$/\r/' "$f"; done
rm -f "$DIST/$W.zip"
(cd "$STAGE" && zip -qr9 "$DIST/$W.zip" "$W")

ls -la "$DIST/$L.tar.gz" "$DIST/$W.zip"
(cd "$DIST" && sha256sum "$L.tar.gz" "$W.zip" > "toksim-$VERSION-SHA256SUMS.txt")
echo "done"
