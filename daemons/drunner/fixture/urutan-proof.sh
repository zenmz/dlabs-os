#!/usr/bin/env bash
# Proof: `requires` decides the start order, and a cycle is rejected with its path
# named.
#
# STATED LIMIT, and it matters so that nobody leans on a guarantee never given:
# `requires` guarantees B is TOLD TO RUN after A is told to run. It does NOT guarantee A
# is ready to serve when B starts. Readiness is guaranteed by A's own health check, and
# the two are deliberately separate — a unit that waits indefinitely for its predecessor
# to be healthy would hang forever if the predecessor never becomes healthy.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-urutan}"
R="$DIR/root"; RT="$DIR/rt"

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"
siapkan_rt "$RT"

# c requires b, b requires a. The correct start order: a, b, c — and that order is NOT
# the alphabetical order of their slugs nor their registration order, so the correct
# result cannot be born from coincidence.
for u in urut-a urut-b urut-c; do
  mkdir -p "$R/daemons/$u"
  cp "$R/daemons/tidur/tidur" "$R/daemons/$u/$u"
  chmod +x "$R/daemons/$u/$u"
done
unit_json "$R" urut-c '{"program":["{SOURCE}/urut-c"],"requires":["urut-b"]}'
unit_json "$R" urut-a '{"program":["{SOURCE}/urut-a"]}'
unit_json "$R" urut-b '{"program":["{SOURCE}/urut-b"],"requires":["urut-a"]}'

# Marked as managed BEFORE the runner starts, so that what decides the order is the
# resolution of requires — not the order of commands in this script.
for u in urut-c urut-a urut-b; do
  "$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" "$u" > /dev/null 2>&1
done

nyalakan_runner "$R" "$RT" || exit 1
tunggu_status urut-c running 15 || { echo "   FAIL  urut-c not running"; GAGAL=$((GAGAL+1)); }

echo "== the start order follows requires"
URUTAN=$(grep -o 'urut-[abc]' "$RT/serve.log" | awk '!lihat[$0]++' | tr '\n' ' ' | sed 's/ $//')
cek "start order" "$URUTAN" "urut-a urut-b urut-c"

echo
echo "== the stop order is the reverse"
matikan_runner
BERHENTI=$(grep -o 'urut-[abc]' "$R/storage/logs/drunner/urut-a.log" 2>/dev/null | head -1)
# What can be observed from outside: all three really stop, none is left alive. The stop
# order itself is guaranteed by code (urut.Balik) and tested in go test — not here,
# because its only trace outside the process is a timestamp with one-second resolution
# that cannot separate three units stopping in less time than that.
SISA=$(pgrep -f "$R/daemons/urut-" 2>/dev/null | wc -l | tr -d ' ')
cek "no unit is left alive" "$SISA" "0"

echo
echo "== requires pointing at an unknown unit: reported, not kept quiet"
unit_json "$R" urut-a '{"program":["{SOURCE}/urut-a"],"requires":["tak-pernah-ada"]}'
DOK=$("$BIN" doctor --root "$R" 2>&1)
memuat "the ghost unit is named" "$DOK" "tak-pernah-ada"
memuat "stated that the unit still runs" "$DOK" "the unit still runs"

echo
echo "== a cycle is rejected, and its path is named"
unit_json "$R" urut-a '{"program":["{SOURCE}/urut-a"],"requires":["urut-c"]}'
DOK=$("$BIN" doctor --root "$R" 2>&1)
KODE=$?
memuat "cycle detected" "$DOK" "CYCLE"
memuat "the path is written, not just 'there is a cycle'" "$DOK" "->"
cek "doctor exits with the error code" "$KODE" "1"

ringkas_hasil
