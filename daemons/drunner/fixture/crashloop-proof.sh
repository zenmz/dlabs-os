#!/usr/bin/env bash
# Proof: a permanently broken unit STOPS being retried, and stopping has a readable
# name.
#
# launchd restarts forever. A unit that can never start looks exactly like a healthy one
# there — both are "in the list" — and its only trace is a log file growing silently.
# What is demanded here: after N attempts within one window the unit enters the
# crashloop state and the runner STOPS, instead of trying ever more slowly.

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

# CONTROL: the EXACT same unit, only its crashloop threshold loosened.
# Without it, "entered crashloop" is also green on an implementation that gives up on
# the first attempt — and what is then tested is not the threshold but the fact that the
# unit does fail.
unit_json "$R" runtuh-longgar '{
  "program":["{SOURCE}/runtuh-longgar"],
  "restart":"on-failure",
  "backoff":{"min":"100ms","max":"200ms","factor":1},
  "crashloop":{"restarts":500,"window":"60s"}
}'

nyalakan_runner "$R" "$RT" || exit 1
"$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" runtuh > /dev/null 2>&1
"$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" runtuh-longgar > /dev/null 2>&1

echo "== a broken unit stops being retried"
if tunggu_status runtuh crashloop 20; then
  echo "   ok    status = crashloop"
else
  echo "   FAIL  status = $(status_unit runtuh), expected crashloop"
  GAGAL=$((GAGAL + 1))
fi

N1=$(restart_unit runtuh)
lebih_dari "attempts before giving up" "$N1" 2

# What tells "stopped" from "retrying more slowly": the number must not move again. This
# unit's maximum backoff is 200ms, so 5 idle seconds mean it really stopped, not that it
# merely hasn't gotten around to it.
sleep 5
N2=$(restart_unit runtuh)
cek "attempts stopped growing" "$N2" "$N1"

LOG=$(cat "$R/storage/logs/drunner/runtuh-error.log" 2>/dev/null)
memuat "the cause is written in the unit log"   "$LOG" "crashloop"
memuat "how to recover is mentioned too"        "$LOG" "drunnerd start runtuh"
memuat "the cause is readable through the API"  "$(api GET /units/runtuh)" "crashloop"

echo
echo "== CONTROL: a loose threshold does NOT enter crashloop"
ST=$(status_unit runtuh-longgar)
NL=$(restart_unit runtuh-longgar)
if [ "$ST" = "crashloop" ]; then
  echo "   FAIL  runtuh-longgar entered crashloop although its threshold is 500"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    runtuh-longgar is not crashlooping (status $ST)"
fi
lebih_dari "runtuh-longgar is still retried repeatedly" "$NL" "$N2"

echo
echo "== brought back up by hand"
# A crashloop unit must be revivable without restarting the runner: otherwise one broken
# unit holds six other daemons hostage until someone reboots the runner.
api POST "/units/runtuh/start" > /dev/null
sleep 1
N3=$(restart_unit runtuh)
lebih_dari "retried again after a manual start" "$N3" "$N2"

ringkas_hasil
