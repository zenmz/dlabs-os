#!/usr/bin/env bash
# Proof: a runner that dies abruptly does not take its units down, and the replacement
# runner ADOPTS the still-living processes — neither duplicating nor killing them.
#
# This carries the whole "one launchd" plan. Once seven daemons depend on one runner,
# `kill -9` on that runner has three possible endings: (a) everything dies with it —
# worse than today; (b) everything is duplicated — a second metricsd fights for port
# 3030 and the loser crash-loops; (c) adoption. Only (c) is acceptable, and the
# difference is invisible from reading the code: all three look like "runner is back
# and status is running".
#
# STATED LIMIT: this script proves adoption through the same PID, a process age that did
# not reset, and a process count that stays one. It does NOT prove that the unit kept
# its client connections while the runner was down — the runner is on no unit's data path.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-adopsi}"
R="$DIR/root"; RT="$DIR/rt"

bersih() {
  matikan_runner
  pkill -f "$R/daemons/tidur/tidur" 2>/dev/null
}
trap bersih EXIT

jumlah_tidur() { pgrep -f "$R/daemons/tidur/tidur" 2>/dev/null | wc -l | tr -d ' '; }

siapkan_root "$R"
siapkan_rt "$RT"
unit_json "$R" tidur '{"program":["{SOURCE}/tidur"],"stop_timeout":"5s"}'

echo "== first round: unit started by the runner"
nyalakan_runner "$R" "$RT" || exit 1
"$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" tidur > /dev/null 2>&1
tunggu_status tidur running 10 || { echo "   FAIL  tidur never ran"; GAGAL=$((GAGAL+1)); }

PID_AWAL=$(pid_unit tidur)
lebih_dari "initial pid" "$PID_AWAL" 0
cek "tidur process count" "$(jumlah_tidur)" "1"

echo
echo "== runner SIGKILLed: the unit must NOT die with it"
RPID=$RUNNER_PID
kill -9 "$RPID" 2>/dev/null
wait "$RPID" 2>/dev/null
RUNNER_PID=""
sleep 1
if kill -0 "$PID_AWAL" 2>/dev/null; then
  echo "   ok    unit survived the runner's death (pid $PID_AWAL)"
else
  echo "   FAIL  unit died with the runner — this is what must never happen"
  GAGAL=$((GAGAL + 1))
fi

echo
echo "== a hurried second instance is REFUSED, not piled on"
# The SIGKILLed runner never released its lock. Its replacement must EXIT, neither
# waiting nor forcing: two runners that both feel entitled would spawn a second copy of
# every unit.
"$BIN" serve --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" \
    --log-dir "$R/storage/logs/drunner" > "$DIR/tolak.log" 2>&1
KODE=$?
cek "second instance exit code" "$KODE" "3"
memuat "refusal reason is stated" "$(cat "$DIR/tolak.log")" "another drunnerd is running"
cek "tidur process count unchanged" "$(jumlah_tidur)" "1"

echo
echo "== after the stale lock: adoption, not duplication"
# Wait, don't delete the lock. Deleting it in the test would exercise a path production
# never takes — nothing there deletes anything.
sleep 16
nyalakan_runner "$R" "$RT" || exit 1
tunggu_status tidur running 10 || { echo "   FAIL  tidur not running after the runner came back"; GAGAL=$((GAGAL+1)); }

PID_SESUDAH=$(pid_unit tidur)
cek "SAME pid (adopted, not re-spawned)" "$PID_SESUDAH" "$PID_AWAL"
cek "tidur process count still one"      "$(jumlah_tidur)" "1"
memuat "adoption recorded in the unit log" "$(cat "$R/storage/logs/drunner/tidur.log")" "adopted"

echo
echo "== CONTROL: a record that fails verification is NOT adopted & NOT killed"
# Without this part, "adoption succeeded" is also green on an implementation that adopts
# any PID that happens to be alive — and such an implementation would adopt (then kill)
# someone else's process once the OS recycles the PID number.
# The runner is SIGKILLed again, NOT stopped cleanly: a clean stop also stops the unit
# and deletes its process record, leaving nothing to sabotage — and the control would
# "pass" without testing anything.
RPID=$RUNNER_PID
kill -9 "$RPID" 2>/dev/null
wait "$RPID" 2>/dev/null
RUNNER_PID=""
sleep 1

SEBELUM=$(sqlite3 "$RT/runner.sqlite" "SELECT mulai_pada FROM proses WHERE slug='tidur';" 2>/dev/null)
if [ -z "$SEBELUM" ]; then
  echo "   FAIL  no process record to sabotage — this control tests nothing"
  echo "         (is sqlite3 installed? record deleted? check before trusting the results above)"
  GAGAL=$((GAGAL + 1))
  ringkas_hasil
fi

sqlite3 "$RT/runner.sqlite" \
  "UPDATE proses SET mulai_pada = 'Thu Jan  1 00:00:00 1970' WHERE slug = 'tidur';" 2>/dev/null
cek "start time forged" \
  "$(sqlite3 "$RT/runner.sqlite" "SELECT mulai_pada FROM proses WHERE slug='tidur';" 2>/dev/null)" \
  "Thu Jan  1 00:00:00 1970"

sleep 16
nyalakan_runner "$R" "$RT" || exit 1
tunggu_status tidur running 10 || { echo "   FAIL  tidur not running"; GAGAL=$((GAGAL+1)); }

PID_KONTROL=$(pid_unit tidur)
if [ "$PID_KONTROL" = "$PID_AWAL" ]; then
  echo "   FAIL  pid $PID_KONTROL adopted although its verification must fail"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    different pid ($PID_KONTROL != $PID_AWAL) — the rotten record is not adopted"
fi
if kill -0 "$PID_AWAL" 2>/dev/null; then
  echo "   ok    old process NOT killed (pid $PID_AWAL) — the runner does not shoot what is not its own"
else
  echo "   FAIL  old process killed although the runner cannot prove it is its own"
  GAGAL=$((GAGAL + 1))
fi
memuat "discarded record is reported" "$(cat "$RT/serve.log")" "process records discarded"

kill -9 "$PID_AWAL" 2>/dev/null

ringkas_hasil
