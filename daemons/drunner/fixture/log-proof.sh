#!/usr/bin/env bash
# Pembuktian: log unit berotasi, batas simpannya ditegakkan, dan aliran barisnya
# TIDAK berhenti sesudah rotasi.
#
# Yang gampang lolos di sini adalah yang terakhir. Rotasi copy-truncate membuat
# berkasnya menyusut mendadak, dan pembaca yang menyimpan posisi baca akan
# selamanya menunggu di posisi yang lebih besar dari ukuran berkas — log berhenti
# mengalir tanpa satu galat pun, dan panel yang menampilkannya terlihat seperti
# unit yang berhenti bekerja.
#
# BATAS YANG DINYATAKAN: copy-truncate punya balapan yang tak bisa dihilangkan —
# baris yang ditulis anak antara penyalinan dan pemotongan hilang. Itu harga
# dari fd berkas yang diwarisi, dan fd berkas dipilih karena pipe tak selamat
# dari adopsi. Skrip ini karena itu TIDAK menuntut "nol baris hilang"; yang
# dituntut adalah isi lama tersimpan, berkas utama tak tumbuh tanpa batas, dan
# aliran barisnya pulih.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-log}"
R="$DIR/root"; RT="$DIR/rt"
LOGDIR="$R/storage/logs/drunner"

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"
siapkan_rt "$RT"

unit_json "$R" cerewet '{
  "program":["{SOURCE}/cerewet"],
  "log":{"max_size":"4KB","keep":2}
}'
"$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" cerewet > /dev/null 2>&1
nyalakan_runner "$R" "$RT" || exit 1
tunggu_status cerewet jalan 10 || { echo "   GAGAL cerewet tak jalan"; GAGAL=$((GAGAL+1)); }

echo "== baris sampai ke berkas dan ke API"
sleep 3
BARIS_API=$(api GET "/units/cerewet/logs?tail=5" | python3 -c "
import json,sys
print(len(json.load(sys.stdin)['baris']))")
lebih_dari "baris terbaca lewat API" "$BARIS_API" 0
memuat "isinya memang dari unit" "$(api GET "/units/cerewet/logs?tail=5")" "cerewet"

echo
echo "== rotasi terjadi dan batas simpan ditegakkan"
# Pemeriksa ukuran berjalan tiap 5 detik; empat putaran sudah cukup untuk
# melewati ambang 4KB berkali-kali.
sleep 22

if [ -f "$LOGDIR/cerewet.log.1" ]; then
  echo "   ok    berkas rotasi .1 ada"
else
  echo "   GAGAL .1 tak pernah dibuat — rotasinya tak pernah jalan, dan pemeriksaan di bawah tak menguji apa pun"
  GAGAL=$((GAGAL + 1))
  ringkas_hasil
fi

if [ -f "$LOGDIR/cerewet.log.3" ]; then
  echo "   GAGAL .3 ada padahal keep=2 — batas simpan tak ditegakkan, disk akan penuh diam-diam"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    .3 tidak ada (keep=2 ditegakkan)"
fi

UKURAN=$(wc -c < "$LOGDIR/cerewet.log" | tr -d ' ')
# Berkas utama boleh melewati ambang sedikit di antara dua pemeriksaan; yang
# tak boleh adalah tumbuh tanpa batas. 20x ambang sudah jauh di luar itu.
kurang_dari "ukuran berkas utama (byte)" "$UKURAN" 81920

echo
echo "== aliran baris PULIH sesudah rotasi"
# Inilah yang paling mudah lolos: pembaca yang tak menangani pemotongan berhenti
# memancarkan baris selamanya, tanpa galat.
TERAKHIR_1=$(api GET "/units/cerewet/logs?tail=1" | python3 -c "
import json,sys
b=json.load(sys.stdin)['baris']
print(b[-1]['teks'] if b else '')")
sleep 3
TERAKHIR_2=$(api GET "/units/cerewet/logs?tail=1" | python3 -c "
import json,sys
b=json.load(sys.stdin)['baris']
print(b[-1]['teks'] if b else '')")

if [ -z "$TERAKHIR_2" ]; then
  echo "   GAGAL tak ada baris sama sekali sesudah rotasi"
  GAGAL=$((GAGAL + 1))
elif [ "$TERAKHIR_1" = "$TERAKHIR_2" ]; then
  echo "   GAGAL baris berhenti mengalir sesudah rotasi (masih '$TERAKHIR_2')"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    baris terus mengalir sesudah rotasi"
fi

echo
echo "== SSE menyiarkan baris yang sama"
TOK=$(cat "$RT/token")
SSE=$(curl -fsS --max-time 4 -H "X-Drunner-Token: $TOK" "http://127.0.0.1:$PORT/stream" 2>/dev/null | head -c 4000)
memuat "peristiwa keadaan dikirim lebih dulu" "$SSE" "event: keadaan"
memuat "baris log ikut disiarkan"             "$SSE" "event: log"

ringkas_hasil
