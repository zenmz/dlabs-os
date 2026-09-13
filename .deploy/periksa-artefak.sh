#!/usr/bin/env bash
# Periksa komposisi satu artefak rilis. Dipakai CI dan bisa dijalankan tangan:
#
#   .deploy/periksa-artefak.sh storage/app/bundles/dlabsos-core-v1-linux-amd64.tar.gz
#
# Yang diperiksa hanya hal yang absennya SENYAP — engine, binary daemon, aset ter-build,
# node_modules. Artefak yang kehilangan salah satunya tetap terpasang tanpa galat, lalu
# gagal di mesin pemakai, jauh dari sini.
set -euo pipefail

ARSIP="${1:?pakai: periksa-artefak.sh <artefak.tar.gz|artefak.zip>}"
BASE="$(basename "$ARSIP")"
NAMA="${BASE%%.tar.*}"; NAMA="${NAMA%.zip}"

case "$NAMA" in
    *-windows-*) OS=windows ;;
    *-darwin-*)  OS=darwin ;;
    *)           OS=linux ;;
esac

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Artefak: $BASE  ($(du -h "$ARSIP" | cut -f1), os=$OS)"

if [ "$OS" = windows ]; then
    unzip -Z1 "$ARSIP" > "$TMP/isi.txt"
else
    tar tf "$ARSIP" > "$TMP/isi.txt"
fi

gagal() { echo "  GAGAL: $*" >&2; exit 1; }
ada()   { grep -q "/${1}\$" "$TMP/isi.txt" || gagal "hilang dari artefak: $1"; }

# --- yang wajib ada, per-OS ---------------------------------------------------
# Windows tak dapat FrankenPHP (ADR-049): yang dibawa PHP resmi Windows + rr.exe.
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

grep -q '/vendor/autoload.php$' "$TMP/isi.txt" || gagal "hilang: vendor/"
grep -q '/node_modules/'        "$TMP/isi.txt" || gagal "hilang: node_modules/"
echo "  ok  berkas wajib"

# --- engine harus platform yang benar -----------------------------------------
# Saat perakitan berjalan di container dengan pohon kerja di-mount, binary milik mesin host
# (Mach-O di Mac) ada di akar repo dan bisa terpilih tanpa satu keluhan pun. `core:bundle`
# sudah memilih engine dengan MENJALANKANNYA; ini lapisan kedua yang membaca hasilnya.
# Byte pertama dibaca lewat berkas sementara, BUKAN lewat `| head -c`: head menutup pipa
# begitu kenyang, tar/unzip kena SIGPIPE, dan di bawah `pipefail` itu menggagalkan
# pemeriksaan yang sebenarnya lulus.
magic() {
    if [ "$OS" = windows ]; then unzip -p "$ARSIP" "$NAMA/$1" > "$TMP/bin" 2>/dev/null || true
    else tar -xOf "$ARSIP" "$NAMA/$1" > "$TMP/bin" 2>/dev/null || true; fi
    od -An -tx1 -N4 "$TMP/bin" | tr -d ' \n'
}

case "$OS" in
    linux)   [ "$(magic frankenphp)" = "7f454c46" ] || gagal "engine bukan ELF" ;;
    darwin)  case "$(magic frankenphp)" in cffaedfe|cefaedfe|cafebabe) ;; *) gagal "engine bukan Mach-O" ;; esac ;;
    windows) [ "$(magic rr.exe | cut -c1-4)" = "4d5a" ] || gagal "rr.exe bukan PE" ;;
esac
echo "  ok  engine platform benar"

# --- yang TIDAK boleh ikut ----------------------------------------------------
# Direktori build lahir di staging SESUDAH pohon disalin, jadi daftar kecuali penyalinan tak
# pernah melihatnya. `bootstrap/cache/.gitignore` sah — yang dilarang manifest discovery.
grep -qE '/target/|/bootstrap/cache/.+\.php$' "$TMP/isi.txt" \
    && { grep -E '/target/|/bootstrap/cache/.+\.php$' "$TMP/isi.txt" | head >&2; gagal "artefak memuat sisa build"; } || true

# venv Python terikat path absolut mesin perakit; shebang-nya menunjuk folder yang tak ada
# di mesin pemakai, dan itu tak bergejala sebagai galat pemasangan.
grep -q '/\.venv/' "$TMP/isi.txt" && gagal "artefak memuat virtualenv Python" || true

# ADR-038. vendor/ & node_modules/ dikecualikan: paket pihak ketiga membawa tests/-nya
# sendiri dan bukan suite yang bisa dijalankan siapa pun di sini.
MILIK_REPO="$(grep -vE '/(vendor|node_modules)/' "$TMP/isi.txt" || true)"
printf '%s' "$MILIK_REPO" | grep -qE '/(tests|Tests)/' \
    && { printf '%s' "$MILIK_REPO" | grep -E '/(tests|Tests)/' | head >&2; gagal "artefak memuat test milik repo"; } || true

# Paket non-bawaan. Diikat ke AKAR artefak: tanpa jangkar, node_modules/@xyflow/svelte/dist/
# plugins/* ikut terbaca sebagai paket.
TERBAWA="$(grep -oE "^[^/]+/(plugins|widgets)/[^/]+/" "$TMP/isi.txt" | sort -u || true)"
if printf '%s\n' "$TERBAWA" | grep -vE '/(DChat|DMarket|DSystem|AiChat|Greeting|Metrics)/$' | grep -q .; then
    printf '%s\n' "$TERBAWA" | grep -vE '/(DChat|DMarket|DSystem|AiChat|Greeting|Metrics)/$' >&2
    gagal "paket non-bawaan lolos ke artefak"
fi
echo "  ok  tak ada yang menyelinap"

# --- MANIFEST harus menyebut sasaran yang benar -------------------------------
if [ "$OS" = windows ]; then MAN="$(unzip -p "$ARSIP" "$NAMA/MANIFEST.json")"; else MAN="$(tar -xOf "$ARSIP" "$NAMA/MANIFEST.json")"; fi
echo "$MAN" | grep -q "\"os\": \"$OS\"" || gagal "MANIFEST.json tak menyebut os=$OS"
echo "  ok  MANIFEST sesuai sasaran"

echo "  LULUS"
