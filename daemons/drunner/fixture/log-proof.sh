#!/usr/bin/env bash
# Proof: the unit log rotates, its retention limit is enforced, and its line stream does
# NOT stop after rotation.
#
# The last one is the easy one to miss. copy-truncate rotation makes the file shrink
# suddenly, and a reader that keeps its read position waits forever at a position larger
# than the file size — the log stops flowing without a single error, and the panel
# showing it looks like a unit that stopped working.
#
# STATED LIMIT: copy-truncate has a race that cannot be removed — lines the child writes
# between the copy and the truncation are lost. That is the price of the inherited file
# fd, and a file fd was chosen because pipes do not survive adoption. This script
# therefore does NOT demand "zero lines lost"; what it demands is that old content is
# kept, the main file does not grow without bound, and the line stream recovers.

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
tunggu_status cerewet running 10 || { echo "   FAIL  cerewet not running"; GAGAL=$((GAGAL+1)); }

echo "== lines reach the file and the API"
sleep 3
BARIS_API=$(api GET "/units/cerewet/logs?tail=5" | python3 -c "
import json,sys
print(len(json.load(sys.stdin)['baris']))")
lebih_dari "lines readable through the API" "$BARIS_API" 0
memuat "the content really comes from the unit" "$(api GET "/units/cerewet/logs?tail=5")" "cerewet"

echo
echo "== rotation happens and the retention limit is enforced"
# The size checker runs every 5 seconds; four rounds are enough to cross the 4KB
# threshold many times.
sleep 22

if [ -f "$LOGDIR/cerewet.log.1" ]; then
  echo "   ok    rotation file .1 exists"
else
  echo "   FAIL  .1 was never created — rotation never ran, and the checks below test nothing"
  GAGAL=$((GAGAL + 1))
  ringkas_hasil
fi

if [ -f "$LOGDIR/cerewet.log.3" ]; then
  echo "   FAIL  .3 exists although keep=2 — the retention limit is not enforced, the disk would fill silently"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    .3 does not exist (keep=2 enforced)"
fi

UKURAN=$(wc -c < "$LOGDIR/cerewet.log" | tr -d ' ')
# The main file may exceed the threshold slightly between two checks; what it must not
# do is grow without bound. 20x the threshold is far beyond that.
kurang_dari "main file size (bytes)" "$UKURAN" 81920

echo
echo "== the line stream RECOVERS after rotation"
# This is the one that slips through most easily: a reader that does not handle
# truncation stops emitting lines forever, without an error.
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
  echo "   FAIL  no lines at all after rotation"
  GAGAL=$((GAGAL + 1))
elif [ "$TERAKHIR_1" = "$TERAKHIR_2" ]; then
  echo "   FAIL  lines stopped flowing after rotation (still '$TERAKHIR_2')"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    lines keep flowing after rotation"
fi

echo
echo "== SSE broadcasts the same lines"
TOK=$(cat "$RT/token")
SSE=$(curl -fsS --max-time 4 -H "X-Drunner-Token: $TOK" "http://127.0.0.1:$PORT/stream" 2>/dev/null | head -c 4000)
memuat "the state event is sent first" "$SSE" "event: keadaan"
memuat "log lines are broadcast too"   "$SSE" "event: log"

ringkas_hasil
