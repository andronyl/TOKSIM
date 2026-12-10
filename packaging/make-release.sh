#!/usr/bin/env bash
# Build the standalone TOKSIM releases (no Steam, no Nix needed):
#   dist/toksim-<version>-linux-x86_64.tar.gz   (glibc 2.28 or newer)
#   dist/toksim-<version>-linux-x86_64.AppImage (when appimagetool can be fetched)
#   dist/toksim-<version>-windows-x86_64.zip
#   dist/toksim-<version>-sbom.cdx.json         (CycloneDX, when cargo-cyclonedx is installed)
#   dist/toksim-<version>-SHA256SUMS.txt        (+ .minisig when a key is configured)
# The MSI and the macOS bundle are built on their own platforms by the release
# workflow. Builds are reproducible: SOURCE_DATE_EPOCH comes from the commit,
# paths are remapped and archives have fixed order, owners and times.
# Each bundle carries the Piper speech engine and two British English voices
# (plant announcer, broadcast newsreader), the Noto Sans JP font (also built
# into the program) and the manual in English and Japanese.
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
NEWS="en_GB-cori-medium"
NEWS_URL="https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/en/en_GB/cori/medium"
DIST="$ROOT/dist"
STAGE="$ROOT/target/release-stage"

export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --format=%ct 2>/dev/null || echo 0)}"
export CARGO_INCREMENTAL=0
REMAP="--remap-path-prefix=$ROOT=/toksim --remap-path-prefix=${CARGO_TARGET_DIR:-$ROOT/target}=/target --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup"
mkdir -p "$CACHE" "$DIST"
fetch() { [ -s "$CACHE/$2" ] || curl -sSL --fail -o "$CACHE/$2" "$1"; }
fetch "https://github.com/rhasspy/piper/releases/download/$PIPER_TAG/piper_linux_x86_64.tar.gz" piper_linux_x86_64.tar.gz
fetch "https://github.com/rhasspy/piper/releases/download/$PIPER_TAG/piper_windows_amd64.zip" piper_windows_amd64.zip
fetch "$VOICE_URL/$VOICE.onnx" "$VOICE.onnx"
fetch "$VOICE_URL/$VOICE.onnx.json" "$VOICE.onnx.json"
fetch "$NEWS_URL/$NEWS.onnx" "$NEWS.onnx"
fetch "$NEWS_URL/$NEWS.onnx.json" "$NEWS.onnx.json"
fetch "$NEWS_URL/MODEL_CARD" "$NEWS-MODEL_CARD.txt"

echo "== building TOKSIM $VERSION"
(cd "$ROOT" && RUSTFLAGS="-C link-arg=-Wl,--allow-shlib-undefined $REMAP" cargo zigbuild --locked --release --target x86_64-unknown-linux-gnu.2.28 -p toksim)
(cd "$ROOT" && RUSTFLAGS="$REMAP" cargo build --locked --release --target x86_64-pc-windows-gnu -p toksim)
"$ROOT/packaging/sign.sh" windows "$ROOT/target/x86_64-pc-windows-gnu/release/toksim.exe"

# deterministic archives
stamp() { find "$1" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +; }
tgz() { stamp "$STAGE/$2"; tar -C "$STAGE" --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$SOURCE_DATE_EPOCH" -cf - "$2" | gzip -9n > "$1"; }

common() {
    local dir="$1" os="$2"
    mkdir -p "$dir/voices" "$dir/licenses"
    cp "$CACHE/$VOICE.onnx" "$CACHE/$VOICE.onnx.json" "$CACHE/$NEWS.onnx" "$CACHE/$NEWS.onnx.json" "$dir/voices/"
    cp "$ROOT"/packaging/licenses/* "$dir/licenses/"
    cp "$CACHE/$NEWS-MODEL_CARD.txt" "$dir/licenses/voice-cori-MODEL_CARD.txt"
    cp "$ROOT/crates/toksim/assets/fonts/OFL.txt" "$dir/licenses/NotoSansJP-OFL.txt"
    sed -e "s/@VERSION@/$VERSION/g" -e "s/@OS@/$os/g" "$ROOT/packaging/README-release.txt" > "$dir/README.txt"
    cp "$ROOT/packaging/CREDITS.txt" "$dir/CREDITS.txt"
    cp "$ROOT/README.md" "$dir/MANUAL.md"
    cp "$ROOT/README.ja.md" "$dir/MANUAL.ja.md"
    mkdir -p "$dir/fonts" && cp "$ROOT/crates/toksim/assets/fonts/NotoSansJP-Regular.otf" "$dir/fonts/"
}

echo "== Linux bundle"
L="toksim-$VERSION-linux-x86_64"
rm -rf "${STAGE:?}/$L" && mkdir -p "$STAGE/$L"
cp "$ROOT/target/x86_64-unknown-linux-gnu/release/toksim" "$STAGE/$L/"
tar -xzf "$CACHE/piper_linux_x86_64.tar.gz" -C "$STAGE/$L"
cp "$ROOT/share/toksim.desktop" "$STAGE/$L/" 2>/dev/null || true
common "$STAGE/$L" Linux
cp "$ROOT/share/toksim.svg" "$STAGE/$L/"
tgz "$DIST/$L.tar.gz" "$L"

echo "== AppImage"
A="$STAGE/toksim.AppDir"
rm -rf "$A" && mkdir -p "$A/usr/bin" "$A/usr/share/toksim"
cp -r "$STAGE/$L/." "$A/usr/share/toksim/"
ln -s ../share/toksim/toksim "$A/usr/bin/toksim"
cp "$ROOT/share/toksim.desktop" "$A/toksim.desktop"
cp "$ROOT/share/toksim.svg" "$A/toksim.svg"
cat > "$A/AppRun" <<'RUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/share/toksim/toksim" "$@"
RUN
chmod +x "$A/AppRun"
rm -f "$DIST/$L.AppImage"
if fetch "https://github.com/AppImage/appimagetool/releases/download/1.9.0/appimagetool-x86_64.AppImage" appimagetool-x86_64.AppImage 2>/dev/null; then
    chmod +x "$CACHE/appimagetool-x86_64.AppImage"
    stamp "$A"
    fetch "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64" appimage-runtime-x86_64 2>/dev/null || true
    RT=(); [ -s "$CACHE/appimage-runtime-x86_64" ] && RT=(--runtime-file "$CACHE/appimage-runtime-x86_64")
    # mksquashfs refuses SOURCE_DATE_EPOCH together with appimagetool's own
    # timestamp option; the AppDir's file times are already fixed above
    env -u SOURCE_DATE_EPOCH ARCH=x86_64 "$CACHE/appimagetool-x86_64.AppImage" --appimage-extract-and-run --no-appstream "${RT[@]}" "$A" "$DIST/$L.AppImage" >/dev/null 2>&1 \
        || { echo "AppImage: appimagetool failed; skipped"; rm -f "$DIST/$L.AppImage"; }
else
    echo "AppImage: appimagetool not available; skipped"
fi

echo "== Windows bundle"
W="toksim-$VERSION-windows-x86_64"
rm -rf "${STAGE:?}/$W" && mkdir -p "$STAGE/$W"
cp "$ROOT/target/x86_64-pc-windows-gnu/release/toksim.exe" "$STAGE/$W/"
(cd "$STAGE/$W" && unzip -q "$CACHE/piper_windows_amd64.zip")
common "$STAGE/$W" Windows
# Windows line endings for the text files
for f in "$STAGE/$W/README.txt" "$STAGE/$W/CREDITS.txt" "$STAGE/$W/MANUAL.md" "$STAGE/$W/MANUAL.ja.md"; do sed -i 's/$/\r/' "$f"; done
rm -f "$DIST/$W.zip"
stamp "$STAGE/$W"
(cd "$STAGE" && find "$W" -print | LC_ALL=C sort | TZ=UTC zip -qX9 "$DIST/$W.zip" -@)

echo "== SBOM"
if cargo cyclonedx --version >/dev/null 2>&1; then
    (cd "$ROOT/crates/toksim" && cargo cyclonedx --format json --spec-version 1.5 --override-filename sbom >/dev/null)
    python3 - "$ROOT/crates/toksim/sbom.json" "$DIST/toksim-$VERSION-sbom.cdx.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
# no timestamps or random serials: the SBOM is as reproducible as the build
d.pop('serialNumber', None)
d.get('metadata', {}).pop('timestamp', None)
json.dump(d, open(sys.argv[2], 'w'), indent=1, sort_keys=True)
PY
    rm -f "$ROOT/crates/toksim/sbom.json"
else
    echo "SBOM: cargo-cyclonedx not installed; skipped"
fi

(cd "$DIST" && ls "toksim-$VERSION"-* | grep -v -e SHA256SUMS -e minisig | LC_ALL=C sort | xargs sha256sum > "toksim-$VERSION-SHA256SUMS.txt")
"$ROOT/packaging/sign.sh" checksums "$DIST/toksim-$VERSION-SHA256SUMS.txt"
cat "$DIST/toksim-$VERSION-SHA256SUMS.txt"
echo "done"
