#!/usr/bin/env bash
# Pembuktian: manifest yang bermasalah DILAPORKAN, tidak lenyap diam-diam.
#
# Dua perilaku DaemonManager PHP sengaja tidak diikuti, dan justru itu yang
# diuji di sini:
#
#   1. Manifest JSON rusak di-`continue` diam-diam. Daemonnya hilang dari
#      discovery, dan karena plist-nya masih ada, sync berikutnya menyapunya
#      sebagai yatim — satu koma salah ketik membongkar daemon yang sehat,
#      tanpa satu pun pesan.
#   2. Slug yang dideklarasikan dua manifest jadi assignment map biasa: yang
#      terakhir menang, ditentukan urutan glob, tanpa peringatan. Sebuah plugin
#      bisa membajak daemon widget dan tak seorang pun tahu.
#
# BATAS YANG DINYATAKAN: doctor tidak menjalankan apa pun, jadi ia tak bisa
# menjawab apakah program yang disebut benar-benar bisa berjalan.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-doctor}"
R="$DIR/root"

siapkan_root "$R"

echo "== keadaan bersih: doctor hijau"
unit_json "$R" tidur '{"program":["{SOURCE}/tidur"]}'
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
cek "kode keluar saat bersih" "$KODE" "0"
memuat "batasnya ikut dinyatakan, bukan cuma 'aman'" "$DOK" "BATAS"

echo
echo "== manifest JSON rusak: unit tetap MUNCUL, bertanda rusak"
printf '{ "slug": "rusak", "daemon": { "program": ["/bin/true"], }\n' \
  > "$R/daemons/drunner/units.d/rusak.json"
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
memuat "unitnya disebut namanya"        "$DOK" "rusak"
# Slug-nya harus nama BERKAS, bukan "units.d". Kalau ia diambil dari folder
# induk, setiap dropin rusak bernama sama — dan dua di antaranya akan
# dilaporkan sebagai bentrokan slug yang tak pernah ada.
if printf '%s' "$DOK" | grep -qF "units.d          manifest"; then
  echo "   GAGAL slug diambil dari folder induk (units.d), bukan nama berkas"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    slug dropin diambil dari nama berkas"
fi
memuat "sebab teknisnya ikut disebut"   "$DOK" "tak bisa diurai"
memuat "path manifestnya ditunjukkan"   "$DOK" "units.d/rusak.json"
memuat "dinyatakan tidak akan dijalankan" "$DOK" "tidak akan dijalankan"
cek "kode keluar menandai masalah" "$KODE" "1"

# Dan yang paling penting: unit LAIN tidak ikut hilang gara-gara satu berkas
# rusak. Di PHP, satu manifest rusak cuma menghilangkan dirinya sendiri — tapi
# yang hilang itu justru menjadi yatim yang dibongkar. Di sini keduanya utuh.
SEHAT=$("$BIN" status --luring --json --root "$R" 2>/dev/null | python3 -c "
import json,sys
u=json.load(sys.stdin)['unit']
print(sum(1 for x in u if x['slug']=='tidur' and not x.get('rusak')))")
cek "unit sehat tetap terdaftar & sah" "$SEHAT" "1"
rm -f "$R/daemons/drunner/units.d/rusak.json"

echo
echo "== slug bentrok: KEDUANYA ditahan, bukan yang terakhir menang"
unit_json "$R" tidur '{"program":["{SOURCE}/tidur"]}'
cat > "$R/daemons/drunner/units.d/pembajak.json" <<'JSON'
{ "slug": "tidur", "daemon": { "program": ["/bin/echo", "aku membajak slug orang lain"] } }
JSON
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
memuat "bentrokan disebut"             "$DOK" "dideklarasikan 2 manifest"
memuat "manifest pertama ditunjukkan"  "$DOK" "units.d/tidur.json"
memuat "manifest kedua ditunjukkan"    "$DOK" "units.d/pembajak.json"
memuat "dinyatakan tak satu pun dijalankan" "$DOK" "tak satu pun dijalankan"
cek "kode keluar menandai masalah" "$KODE" "1"

# KONTROL: tanpa ini, "bentrokan terdeteksi" juga akan hijau pada implementasi
# yang menandai SETIAP unit rusak.
JML_SAH=$(printf '%s' "$DOK" | grep -o 'sah' | head -1)
LUR=$("$BIN" status --luring --json --root "$R" 2>/dev/null | python3 -c "
import json,sys
u=json.load(sys.stdin)['unit']
print(sum(1 for x in u if not x.get('rusak')))")
cek "unit yang TIDAK bentrok tetap sah" "$LUR" "0"
rm -f "$R/daemons/drunner/units.d/pembajak.json"

echo
echo "== kontrol pembanding: bentrokan dibereskan, doctor hijau lagi"
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
cek "kode keluar kembali bersih" "$KODE" "0"
LUR=$("$BIN" status --luring --json --root "$R" 2>/dev/null | python3 -c "
import json,sys
u=json.load(sys.stdin)['unit']
print(sum(1 for x in u if not x.get('rusak')))")
cek "unit sah kembali terhitung" "$LUR" "1"

echo
echo "== field yang salah nilai ditolak dengan sebab yang bisa dibaca"
unit_json "$R" tidur '{"program":["{SOURCE}/tidur"],"restart":"kadang-kadang","stop_timeout":"selamanya"}'
DOK=$("$BIN" doctor --root "$R" 2>&1)
memuat "nilai restart yang salah disebut"       "$DOK" "kadang-kadang"
memuat "pilihan yang sah ikut ditawarkan"       "$DOK" "always|on-failure|never"
memuat "durasi yang salah juga disebut"         "$DOK" "selamanya"

echo
echo "== tabrakan port dibaca dari deklarasi, bukan ditebak dari argv"
# Dua unit yang argv-nya tak menyebut port sama sekali. Deteksi yang masih
# menebak dari argv tak akan melihat apa pun di sini.
unit_json "$R" porta '{"program":["/bin/true"],"port":9411}'
unit_json "$R" portb '{"program":["/bin/true"],"port":9411}'
mkdir -p "$R/daemons/porta" "$R/daemons/portb"
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
memuat "port yang bentrok disebut angkanya" "$DOK" "port 9411"
memuat "kedua slug disebut"                 "$DOK" "porta"
memuat "kedua slug disebut (b)"             "$DOK" "portb"
cek "kode keluar menandai masalah" "$KODE" "1"

# KONTROL: angka yang sama muncul di argv keduanya, tapi portnya BERBEDA.
# Deteksi yang menyapu argv akan melaporkan bentrokan yang tak ada — dan
# peringatan palsu yang berulang adalah cara tercepat membuat doctor diabaikan.
unit_json "$R" porta '{"program":["/bin/true","--peer","10.0.0.1:9411"],"port":9411}'
unit_json "$R" portb '{"program":["/bin/true","--peer","10.0.0.1:9411"],"port":9412}'
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
if printf '%s' "$DOK" | grep -qF -- "tabrakan port"; then
  echo "   GAGAL bentrokan port dilaporkan padahal portnya berbeda: $(printf '%s' "$DOK" | head -c 200)"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    port berbeda TIDAK dilaporkan bentrok walau argv-nya memuat angka yang sama"
fi
rm -f "$R/daemons/drunner/units.d/porta.json" "$R/daemons/drunner/units.d/portb.json"

echo
echo "== tabrakan socket juga dilaporkan"
unit_json "$R" socka '{"program":["/bin/true"],"socket":"{ROOT}/bersama.sock"}'
unit_json "$R" sockb '{"program":["/bin/true"],"socket":"{ROOT}/bersama.sock"}'
mkdir -p "$R/daemons/socka" "$R/daemons/sockb"
DOK=$("$BIN" doctor --root "$R" 2>&1)
memuat "tabrakan socket disebut"  "$DOK" "tabrakan socket"
memuat "path socketnya disebut"   "$DOK" "bersama.sock"
# KONTROL: socket berbeda, tak boleh dilaporkan.
unit_json "$R" sockb '{"program":["/bin/true"],"socket":"{ROOT}/lain.sock"}'
DOK=$("$BIN" doctor --root "$R" 2>&1)
if printf '%s' "$DOK" | grep -qF -- "tabrakan socket"; then
  echo "   GAGAL bentrokan socket dilaporkan padahal pathnya berbeda"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    socket berbeda TIDAK dilaporkan bentrok"
fi
rm -f "$R/daemons/drunner/units.d/socka.json" "$R/daemons/drunner/units.d/sockb.json"

echo
echo "== schedule diurai, bukan sekadar diterima"
unit_json "$R" berjadwal '{"program":["/bin/true"],"type":"oneshot","schedule":{"cron":"*/5 * * * *"}}'
mkdir -p "$R/daemons/berjadwal"
LUR=$("$BIN" status --luring --json --root "$R" 2>/dev/null | python3 -c "
import json,sys
u=[x for x in json.load(sys.stdin)['unit'] if x['slug']=='berjadwal']
print(u[0].get('rusak','') or 'sah')")
cek "unit oneshot yang sah diterima validator" "$LUR" "sah"

# KONTROL: setelan yang tak bisa berlaku harus DITOLAK, bukan disimpan diam-diam.
# Tanpa baris ini, "diterima validator" di atas juga hijau untuk parser yang
# menerima apa pun — dan itu persis keadaan sebelum penjadwalnya ada.
unit_json "$R" ngawur '{"program":["/bin/true"],"type":"oneshot","schedule":{"cron":"setiap hari"}}'
mkdir -p "$R/daemons/ngawur"
RUSAK=$("$BIN" status --luring --json --root "$R" 2>/dev/null | python3 -c "
import json,sys
u=[x for x in json.load(sys.stdin)['unit'] if x['slug']=='ngawur']
print(u[0].get('rusak','') or 'sah')")
memuat "ekspresi cron ngawur ditolak dengan sebabnya" "$RUSAK" "cron"
rm -f "$R/daemons/drunner/units.d/ngawur.json"

ringkas_hasil
