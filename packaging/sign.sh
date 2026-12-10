#!/usr/bin/env bash
# Signing hooks. Each signs with what is configured and otherwise skips with a
# notice, so unsigned builds (forks, local builds) still succeed.
#
#   packaging/sign.sh windows <file.exe|file.msi>...   Authenticode
#       WINDOWS_SIGN_PFX (path or base64 of a .pfx), WINDOWS_SIGN_PASSWORD;
#       uses osslsigncode (Linux) or signtool (Windows)
#   packaging/sign.sh macos <file>...                  codesign
#       APPLE_SIGN_IDENTITY
#   packaging/sign.sh checksums <SHA256SUMS>           minisign
#       MINISIGN_SECRET_KEY (key file contents), MINISIGN_PASSWORD
set -euo pipefail
kind="${1:?usage: sign.sh windows|macos|checksums files...}"; shift
skip() { echo "sign.sh: $1 not configured; $kind signing skipped"; exit 0; }
TS_URL="${SIGN_TIMESTAMP_URL:-http://timestamp.digicert.com}"

case "$kind" in
windows)
    [ -n "${WINDOWS_SIGN_PFX:-}" ] || skip WINDOWS_SIGN_PFX
    pfx="$WINDOWS_SIGN_PFX"
    if [ ! -f "$pfx" ]; then pfx="$(mktemp --suffix=.pfx)"; echo "$WINDOWS_SIGN_PFX" | base64 -d > "$pfx"; fi
    for f in "$@"; do
        if command -v osslsigncode >/dev/null; then
            osslsigncode sign -pkcs12 "$pfx" -pass "${WINDOWS_SIGN_PASSWORD:-}" -n "TOKSIM" -t "$TS_URL" -in "$f" -out "$f.signed"
            mv "$f.signed" "$f"
        elif command -v signtool >/dev/null; then
            signtool sign /f "$pfx" /p "${WINDOWS_SIGN_PASSWORD:-}" /fd sha256 /tr "$TS_URL" /td sha256 "$f"
        else
            skip "osslsigncode/signtool"
        fi
        echo "sign.sh: signed $f"
    done
    ;;
macos)
    [ -n "${APPLE_SIGN_IDENTITY:-}" ] || skip APPLE_SIGN_IDENTITY
    for f in "$@"; do codesign --force --timestamp --options runtime --sign "$APPLE_SIGN_IDENTITY" "$f"; echo "sign.sh: signed $f"; done
    ;;
checksums)
    [ -n "${MINISIGN_SECRET_KEY:-}" ] || skip MINISIGN_SECRET_KEY
    command -v minisign >/dev/null || skip minisign
    key="$(mktemp)"; trap 'rm -f "$key"' EXIT
    printf '%s\n' "$MINISIGN_SECRET_KEY" > "$key"
    for f in "$@"; do
        printf '%s\n' "${MINISIGN_PASSWORD:-}" | minisign -S -s "$key" -m "$f" -t "TOKSIM release checksums"
        echo "sign.sh: signed $f -> $f.minisig"
    done
    ;;
*) echo "sign.sh: unknown kind $kind" >&2; exit 2 ;;
esac
