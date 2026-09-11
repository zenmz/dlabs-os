#!/usr/bin/env bash
# Pembuktian: `requires` menentukan urutan menyalakan, dan lingkaran ditolak
# dengan menyebut jalurnya.
#
# BATAS YANG DINYATAKAN, dan ini penting supaya tak ada yang bersandar pada
# jaminan yang tak pernah diberikan: `requires` menjamin B DISURUH JALAN sesudah
# A disuruh jalan. Ia TIDAK menjamin A sudah siap melayani saat B menyala. Yang
# menjamin kesiapan adalah health check milik A, dan keduanya sengaja dipisah —
# unit yang menunggu pendahulunya sehat tanpa batas akan menggantung selamanya
# kalau pendahulunya memang tak pernah sehat.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-urutan}"
R="$DIR/root"; RT="$DIR/rt"

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"
siapkan_rt "$RT"

# c butuh b, b butuh a. Urutan menyalakan yang benar: a, b, c — dan urutan itu
# TIDAK sama dengan urutan abjad slug-nya maupun urutan pendaftarannya, supaya
# hasil yang benar tak bisa lahir dari kebetulan.
for u in urut-a urut-b urut-c; do
  mkdir -p "$R/daemons/$u"
  cp "$R/daemons/tidur/tidur" "$R/daemons/$u/$u"
  chmod +x "$R/daemons/$u/$u"
done
unit_json "$R" urut-c '{"program":["{SOURCE}/urut-c"],"requires":["urut-b"]}'
unit_json "$R" urut-a '{"program":["{SOURCE}/urut-a"]}'
unit_json "$R" urut-b '{"program":["{SOURCE}/urut-b"],"requires":["urut-a"]}'

# Ditandai dikelola SEBELUM runner menyala, supaya yang menentukan urutan adalah
# resolusi requires — bukan urutan pemanggilan perintah di skrip ini.
for u in urut-c urut-a urut-b; do
  "$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" "$u" > /dev/null 2>&1
done

nyalakan_runner "$R" "$RT" || exit 1
tunggu_status urut-c jalan 15 || { echo "   GAGAL urut-c tak jalan"; GAGAL=$((GAGAL+1)); }

echo "== urutan menyalakan mengikuti requires"
URUTAN=$(grep -o 'urut-[abc]' "$RT/serve.log" | awk '!lihat[$0]++' | tr '\n' ' ' | sed 's/ $//')
cek "urutan menyalakan" "$URUTAN" "urut-a urut-b urut-c"

echo
echo "== urutan menghentikan adalah kebalikannya"
matikan_runner
BERHENTI=$(grep -o 'urut-[abc]' "$R/storage/logs/drunner/urut-a.log" 2>/dev/null | head -1)
# Yang bisa diamati dari luar: ketiganya benar-benar berhenti, tak ada yang
# tertinggal hidup. Urutan penghentiannya sendiri dijamin kode (urut.Balik) dan
# diuji di go test — bukan di sini, karena satu-satunya jejaknya di luar proses
# adalah stempel waktu berresolusi detik yang tak bisa memisahkan tiga unit
# yang berhenti dalam waktu kurang dari itu.
SISA=$(pgrep -f "$R/daemons/urut-" 2>/dev/null | wc -l | tr -d ' ')
cek "tak ada unit yang tertinggal hidup" "$SISA" "0"

echo
echo "== requires yang menunjuk unit tak dikenal: dilaporkan, tidak didiamkan"
unit_json "$R" urut-a '{"program":["{SOURCE}/urut-a"],"requires":["tak-pernah-ada"]}'
DOK=$("$BIN" doctor --root "$R" 2>&1)
memuat "unit hantu disebut namanya" "$DOK" "tak-pernah-ada"
memuat "dinyatakan unitnya tetap dijalankan" "$DOK" "tetap dijalankan"

echo
echo "== lingkaran ditolak, dan jalurnya disebut"
unit_json "$R" urut-a '{"program":["{SOURCE}/urut-a"],"requires":["urut-c"]}'
DOK=$("$BIN" doctor --root "$R" 2>&1)
KODE=$?
memuat "lingkaran terdeteksi" "$DOK" "LINGKARAN"
memuat "jalurnya ditulis, bukan cuma 'ada lingkaran'" "$DOK" "->"
cek "doctor keluar dengan kode galat" "$KODE" "1"

ringkas_hasil
