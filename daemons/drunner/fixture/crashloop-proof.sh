#!/usr/bin/env bash
# Pembuktian: unit yang rusak permanen BERHENTI dicoba, dan berhentinya punya
# nama yang bisa dibaca.
#
# launchd merestart selamanya. Unit yang tak pernah bisa menyala di sana
# terlihat persis sama dengan unit yang sehat — keduanya "ada di daftar" — dan
# satu-satunya jejaknya adalah berkas log yang tumbuh diam-diam. Yang dituntut
# di sini: sesudah N percobaan dalam satu jendela, unit masuk keadaan crashloop
# dan runner BERHENTI, bukan terus mencoba lebih pelan.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-crashloop}"
R="$DIR/root"; RT="$DIR/rt"

trap 'matikan_runner' EXIT

siapkan_root "$R"
siapkan_rt "$RT"
mkdir -p "$R/daemons/runtuh-longgar"
cp "$R/daemons/runtuh/runtuh" "$R/daemons/runtuh-longgar/runtuh-longgar"
chmod +x "$R/daemons/runtuh-longgar/runtuh-longgar"

unit_json "$R" runtuh '{
  "program":["{SOURCE}/runtuh"],
  "restart":"on-failure",
  "backoff":{"min":"100ms","max":"200ms","factor":1},
  "crashloop":{"restarts":3,"window":"60s"}
}'

# KONTROL: unit yang SAMA persis, hanya ambang crashloop-nya dilonggarkan.
# Tanpa ia, "masuk crashloop" juga akan hijau pada implementasi yang menyerah
# pada percobaan pertama — dan yang teruji lalu bukan ambangnya, melainkan
# bahwa unitnya memang gagal.
unit_json "$R" runtuh-longgar '{
  "program":["{SOURCE}/runtuh-longgar"],
  "restart":"on-failure",
  "backoff":{"min":"100ms","max":"200ms","factor":1},
  "crashloop":{"restarts":500,"window":"60s"}
}'

nyalakan_runner "$R" "$RT" || exit 1
"$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" runtuh > /dev/null 2>&1
"$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" runtuh-longgar > /dev/null 2>&1

echo "== unit rusak berhenti dicoba"
if tunggu_status runtuh crashloop 20; then
  echo "   ok    status = crashloop"
else
  echo "   GAGAL status = $(status_unit runtuh), seharusnya crashloop"
  GAGAL=$((GAGAL + 1))
fi

N1=$(restart_unit runtuh)
lebih_dari "percobaan sebelum menyerah" "$N1" 2

# Yang membedakan "berhenti" dari "mencoba lebih pelan": angkanya tak boleh
# bergerak lagi. Backoff maksimum unit ini 200ms, jadi 5 detik diam berarti
# benar-benar berhenti, bukan kebetulan belum sempat.
sleep 5
N2=$(restart_unit runtuh)
cek "percobaan berhenti bertambah" "$N2" "$N1"

LOG=$(cat "$R/storage/logs/drunner/runtuh-error.log" 2>/dev/null)
memuat "sebabnya tertulis di log unit"        "$LOG" "crashloop"
memuat "cara memulihkannya ikut disebut"      "$LOG" "drunnerd start runtuh"
memuat "sebab terbaca lewat API"              "$(api GET /units/runtuh)" "crashloop"

echo
echo "== KONTROL: ambang longgar TIDAK masuk crashloop"
ST=$(status_unit runtuh-longgar)
NL=$(restart_unit runtuh-longgar)
if [ "$ST" = "crashloop" ]; then
  echo "   GAGAL runtuh-longgar masuk crashloop padahal ambangnya 500"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    runtuh-longgar tidak crashloop (status $ST)"
fi
lebih_dari "runtuh-longgar masih dicoba berulang" "$NL" "$N2"

echo
echo "== dihidupkan lagi dengan tangan"
# Unit crashloop harus bisa dibangunkan tanpa merestart runner: kalau tidak,
# satu unit rusak menyandera enam daemon lain sampai ada yang me-reboot runner.
api POST "/units/runtuh/start" > /dev/null
sleep 1
N3=$(restart_unit runtuh)
lebih_dari "dicoba lagi sesudah start manual" "$N3" "$N2"

ringkas_hasil
