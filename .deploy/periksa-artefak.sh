#!/usr/bin/env bash
# Check the composition of a release artifact. Used by CI and runnable by hand:
#
#   .deploy/periksa-artefak.sh storage/app/bundles/dlabsos-core-v1-linux-amd64.tar.gz
#
# Checks only what fails SILENTLY when missing (engine, daemon binaries, built assets,
# node_modules): such an artifact installs without error and breaks on the user's machine.
set -euo pipefail

ARSIP="${1:?usage: periksa-artefak.sh <artifact.tar.gz|artifact.zip>}"
BASE="$(basename "$ARSIP")"
NAMA="${BASE%%.tar.*}"; NAMA="${NAMA%.zip}"

case "$NAMA" in
    *-windows-*) OS=windows ;;
    *-darwin-*)  OS=darwin ;;
    *)           OS=linux ;;
esac

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Artifact: $BASE  ($(du -h "$ARSIP" | cut -f1), os=$OS)"

if [ "$OS" = windows ]; then
    unzip -Z1 "$ARSIP" > "$TMP/isi.txt"
else
    tar tf "$ARSIP" > "$TMP/isi.txt"
fi

gagal() { echo "  FAIL: $*" >&2; exit 1; }
ada()   { grep -q "/${1}\$" "$TMP/isi.txt" || gagal "missing from artifact: $1"; }

# --- required, per OS ---------------------------------------------------------
# Windows has no FrankenPHP: it ships official Windows PHP + rr.exe (docs/00-reference/75-native-release.md).
if [ "$OS" = windows ]; then
    for w in runtime/php.exe runtime/node.exe runtime/npm.cmd runtime/php.cmd \
             runtime/composer.phar rr.exe install.ps1; do ada "$w"; done
    ada "storage/daemons/p2p/p2pd.exe"
    ada "storage/daemons/drunner/drunnerd.exe"
else
    for w in frankenphp runtime/node runtime/npm runtime/php \
             runtime/composer runtime/composer.phar install.sh; do ada "$w"; done
    ada "storage/daemons/p2p/p2pd"
    ada "storage/daemons/drunner/drunnerd"
fi

for w in public/build/manifest.json storage/daemons/drunner/units.d/app-http.json MANIFEST.json; do
    ada "$w"
done

grep -q '/vendor/autoload.php$' "$TMP/isi.txt" || gagal "missing: vendor/"
grep -q '/node_modules/'        "$TMP/isi.txt" || gagal "missing: node_modules/"
echo "  ok  required files"

# --- engine must match the platform -------------------------------------------
# When bundling in a container with the working tree mounted, a host binary (Mach-O on a Mac)
# in the repo root can be picked silently. `core:bundle` already picks by RUNNING the engine;
# this is a second layer reading the result.
# The magic bytes go through a temp file, NOT `| head -c`: head closes the pipe early, tar/unzip
# get SIGPIPE, and under `pipefail` that fails a check that actually passed.
magic() {
    if [ "$OS" = windows ]; then unzip -p "$ARSIP" "$NAMA/$1" > "$TMP/bin" 2>/dev/null || true
    else tar -xOf "$ARSIP" "$NAMA/$1" > "$TMP/bin" 2>/dev/null || true; fi
    od -An -tx1 -N4 "$TMP/bin" | tr -d ' \n'
}

case "$OS" in
    linux)   [ "$(magic frankenphp)" = "7f454c46" ] || gagal "engine is not ELF" ;;
    darwin)  case "$(magic frankenphp)" in cffaedfe|cefaedfe|cafebabe) ;; *) gagal "engine is not Mach-O" ;; esac ;;
    windows) [ "$(magic rr.exe | cut -c1-4)" = "4d5a" ] || gagal "rr.exe is not PE" ;;
esac
echo "  ok  engine matches platform"

# --- must NOT ship ------------------------------------------------------------
# Build dirs appear in staging AFTER the tree is copied, so the copy exclusions never see them.
# `bootstrap/cache/.gitignore` is fine; discovery manifests are not.
grep -qE '/target/|/bootstrap/cache/.+\.php$' "$TMP/isi.txt" \
    && { grep -E '/target/|/bootstrap/cache/.+\.php$' "$TMP/isi.txt" | head >&2; gagal "artifact contains build leftovers"; } || true

# A Python venv is bound to the build machine's absolute paths; its shebangs point at folders missing on the user's machine.
grep -q '/\.venv/' "$TMP/isi.txt" && gagal "artifact contains a Python virtualenv" || true

# Repo tests must not ship (docs/00-reference/72-container-image.md). vendor/ and node_modules/ are excluded:
# third-party packages carry their own tests/.
MILIK_REPO="$(grep -vE '/(vendor|node_modules)/' "$TMP/isi.txt" || true)"
printf '%s' "$MILIK_REPO" | grep -qE '/(tests|Tests)/' \
    && { printf '%s' "$MILIK_REPO" | grep -E '/(tests|Tests)/' | head >&2; gagal "artifact contains repo tests"; } || true

# Non-built-in packages. Anchored at the artifact ROOT, else node_modules/@xyflow/svelte/dist/plugins/* reads as a package.
TERBAWA="$(grep -oE "^[^/]+/(plugins|widgets)/[^/]+/" "$TMP/isi.txt" | sort -u || true)"
if printf '%s\n' "$TERBAWA" | grep -vE '/(DChat|DMarket|DSystem|AiChat|Greeting|Metrics)/$' | grep -q .; then
    printf '%s\n' "$TERBAWA" | grep -vE '/(DChat|DMarket|DSystem|AiChat|Greeting|Metrics)/$' >&2
    gagal "non-built-in package leaked into the artifact"
fi
echo "  ok  nothing leaked"

# --- MANIFEST must name the right target --------------------------------------
if [ "$OS" = windows ]; then MAN="$(unzip -p "$ARSIP" "$NAMA/MANIFEST.json")"; else MAN="$(tar -xOf "$ARSIP" "$NAMA/MANIFEST.json")"; fi
echo "$MAN" | grep -q "\"os\": \"$OS\"" || gagal "MANIFEST.json does not state os=$OS"
echo "  ok  MANIFEST matches target"

echo "  PASS"
