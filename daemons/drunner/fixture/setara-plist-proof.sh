#!/usr/bin/env bash
# Kontrol pembanding utama: discovery Go harus SETIA pada DaemonManager PHP.
#
# Yang dibuktikan di sini bukan "drunnerd bisa membaca manifest". Itu terlalu
# mudah untuk hijau: sebuah pembaca yang salah menyubstitusi token, salah
# menentukan slug, atau lupa memasang PATH runtime tetap akan menghasilkan
# daftar yang terlihat masuk akal. Yang dituntut adalah argv, cwd, dan env-nya
# COCOK PERSIS dengan yang akan dijalankan PHP untuk slug yang sama.
#
# Kenapa kesetiaan itu masih penting padahal runner yang menjalankan daemon di
# mesin ini: di mesin TANPA drunnerd — instalasi baru, CI, image Docker — plist
# yang dirender PHP itulah yang menjalankan daemonnya. Dua pembaca atas satu
# manifest yang menyimpang berarti daemon yang sama berjalan berbeda tergantung
# siapa yang menyalakannya, dan tak ada yang membandingkan keduanya.
#
# Pembandingnya DaemonManager::rencana() — fungsi yang sama yang dipakai
# renderPlist, bukan tiruan empat baris substitusi yang ditulis ulang di sini.
# Tiruan akan hijau selamanya, termasuk saat renderPlist menyimpang darinya.
#
# BATAS YANG DINYATAKAN:
#   - Skrip ini READ-ONLY. Ia tidak menjalankan satu daemon pun, tidak menyentuh
#     launchd, dan tidak menulis apa pun di luar $TMP.
#   - Ia membandingkan RENCANA, bukan proses. Bahwa argv-nya sama tidak berarti
#     programnya ada, bisa dijalankan, atau berhasil menyala.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
BIN="${BIN:-$ROOT/storage/daemons/drunner/drunnerd}"
TMP="${TMP:-/tmp/drunner-setara-proof}"

GAGAL=0
DIPERIKSA=0

cek() {
  if [ "$2" = "$3" ]; then echo "   ok    $1"
  else
    echo "   GAGAL $1"
    echo "         go : $2"
    echo "         php: $3"
    GAGAL=$((GAGAL + 1))
  fi
}

if [ ! -x "$BIN" ]; then
  echo "GAGAL: binary tak ada di $BIN — build dulu:"
  echo "  cd $ROOT/daemons/drunner && go build -o $BIN ."
  exit 1
fi

rm -rf "$TMP"; mkdir -p "$TMP"

echo "== discovery Go"
"$BIN" status --luring --json --root "$ROOT" > "$TMP/go.json" || {
  echo "GAGAL: drunnerd status --luring tak bisa dijalankan"; exit 1; }

echo "== rencana PHP"
# Laravel di-bootstrap langsung, bukan lewat sebuah artisan command: perbandingan
# ini tak boleh menuntut permukaan API baru di aplikasi supaya bisa berjalan.
php -d error_reporting=E_ALL -r '
$root = $argv[1];
require $root."/vendor/autoload.php";
$app = require $root."/bootstrap/app.php";
$app->make(Illuminate\Contracts\Console\Kernel::class)->bootstrap();
$m = $app->make(App\Support\DaemonManager::class);
$out = [];
foreach ($m->discover() as $slug => $config) {
    $out[$slug] = $m->rencana($slug, $config);
}
echo json_encode($out);
' "$ROOT" > "$TMP/php.json" 2> "$TMP/php.err" || {
  echo "GAGAL: DaemonManager tak bisa dipanggil:"; cat "$TMP/php.err"; exit 1; }

JUMLAH_GO=$(python3 -c "import json;print(len(json.load(open('$TMP/go.json'))['unit']))")
JUMLAH_PHP=$(python3 -c "import json;print(len(json.load(open('$TMP/php.json'))))")
echo "   go: $JUMLAH_GO unit · php: $JUMLAH_PHP daemon"
if [ "$JUMLAH_GO" -lt 1 ] || [ "$JUMLAH_PHP" -lt 1 ]; then
  echo "GAGAL: salah satu pembaca menemukan nol — pembandingan di bawah akan lulus tanpa menguji apa pun"
  exit 1
fi

echo
echo "== himpunan slug-nya sendiri harus sama"
# Ini bagian yang tak boleh dilewat: slug PAKET yang cuma dilihat SATU pembaca
# berarti daemon yang menyala di satu mesin dan tidak di mesin lain. Membandingkan
# hanya irisan keduanya akan diam-diam menyembunyikan itu.
#
# Yang dikecualikan cuma dropin `units.d` (asal repo/runtime): PHP memang tak
# pernah memindainya, dan itu bukan penyimpangan melainkan definisi — dropin
# adalah unit milik RUNNER, bukan paket, jadi tak ada plist yang perlu dirender
# untuknya. Menuntut PHP melihatnya berarti menuntut launchd menjalankan sesuatu
# yang justru ada karena runner-lah yang menjalankannya.
#
# Dikecualikan, bukan disembunyikan: jumlah & namanya dicetak di bawah. Pengecualian
# yang tak terlihat adalah cara sebuah penjaga berhenti menjaga tanpa ada yang sadar.
SLUG_GO=$(python3 -c "
import json
BERSAMA = {'widget', 'plugin', 'core'}
print(' '.join(sorted(u['slug'] for u in json.load(open('$TMP/go.json'))['unit']
                      if u.get('asal') in BERSAMA)))")
SLUG_DROPIN=$(python3 -c "
import json
BERSAMA = {'widget', 'plugin', 'core'}
print(' '.join(sorted(u['slug'] for u in json.load(open('$TMP/go.json'))['unit']
                      if u.get('asal') not in BERSAMA)))")
SLUG_PHP=$(python3 -c "
import json
print(' '.join(sorted(json.load(open('$TMP/php.json')))))")

if [ -n "$SLUG_DROPIN" ]; then
  echo "   abai dropin units.d (hanya dilihat runner, memang tak berplist): $SLUG_DROPIN"
fi
if [ -z "$SLUG_GO" ]; then
  echo "GAGAL: nol unit paket di sisi Go — pembandingan di bawah akan lulus tanpa menguji apa pun"
  exit 1
fi
cek "himpunan slug" "$SLUG_GO" "$SLUG_PHP"

echo
echo "== banding argv, cwd, dan env tiap slug"
for slug in $SLUG_GO; do
  ADA_PHP=$(python3 -c "
import json;print('ya' if '$slug' in json.load(open('$TMP/php.json')) else 'tidak')")
  if [ "$ADA_PHP" != "ya" ]; then
    echo "   GAGAL $slug hanya dilihat Go — PHP tak akan pernah merender plist-nya"
    GAGAL=$((GAGAL + 1))
    continue
  fi
  DIPERIKSA=$((DIPERIKSA + 1))

  for bagian in program cwd env; do
    GO_N=$(python3 -c "
import json
u=[x for x in json.load(open('$TMP/go.json'))['unit'] if x['slug']=='$slug'][0]
v=u['$bagian']
print(v if isinstance(v,str) else json.dumps(v, sort_keys=True))")
    PHP_N=$(python3 -c "
import json
v=json.load(open('$TMP/php.json'))['$slug']['$bagian']
print(v if isinstance(v,str) else json.dumps(v, sort_keys=True))")
    cek "$slug $bagian" "$GO_N" "$PHP_N"
  done
done

echo
echo "== slug yang mudah salah"
# Slug blok "daemon" tunggal datang dari manifest.slug, BUKAN daemon.name.
# Kalau suatu saat ada yang "memperbaiki" ini jadi membaca name, seluruh
# artefak di mesin ini (storage/daemons/<slug>) jadi tak ketemu — dan gejalanya
# bukan galat, melainkan unit baru bernama dmigrasid yang runtime dir-nya kosong.
punya() { python3 -c "
import json,sys
print('ya' if any(u['slug']=='$1' for u in json.load(open('$TMP/go.json'))['unit']) else 'tidak')"; }
cek "slug dmigrasi ada (bukan dmigrasid)" "$(punya dmigrasi)" "ya"
cek "slug dmigrasid TIDAK ada"            "$(punya dmigrasid)" "tidak"
cek "slug dcode ada (bukan termd)"        "$(punya dcode)" "ya"
cek "slug termd TIDAK ada"                "$(punya termd)" "tidak"
# Entri array daemons[] justru berslug dari name-nya sendiri.
cek "slug dcode-agent ada (dari daemons[].name)" "$(punya dcode-agent)" "ya"

echo
echo "==================================================================="
echo "diperiksa : $DIPERIKSA slug"
if [ "$DIPERIKSA" -eq 0 ]; then
  echo "GAGAL: nol slug diperiksa — skrip ini tak menguji apa pun."
  exit 1
fi
if [ "$GAGAL" -eq 0 ]; then
  echo "HASIL: hijau"
  exit 0
fi
echo "HASIL: $GAGAL pemeriksaan GAGAL"
exit 1
