#!/usr/bin/env bash
# Proof: a probe whose spacing is IMPOSSIBLE is not used to kill a unit.
#
# The incident that gave birth to it was real. `metrics` was restarted 23 times in 24
# hours, all caused by "context deadline exceeded" on an endpoint that answers in 0.5 ms.
# The gaps between restarts in the history: 32,652 and 40,348 seconds — the length of an
# overnight sleep. What failed was not the daemon but the measurement: the runner read
# the result of a probe made by a frozen process.
#
# HOW IT IS IMITATED HERE: `kill -STOP` to the runner AND its unit, then `CONT`.
#
# WHAT IS NOT IMITATED — and therefore not proven by this script:
#
#   | thing                    | kill -STOP        | real macOS sleep        |
#   |--------------------------|-------------------|-------------------------|
#   | wall clock advances      | yes               | yes                     |
#   | monotonic clock          | ADVANCES too      | stops                   |
#   | network stack            | intact            | torn down               |
#   | idle pooled connections  | stay valid        | become corpses          |
#   | wall clock stepped by NTP| no                | can                     |
#
# The second row is why the decision must NOT lean on wall-vs-monotonic divergence: such
# a predicate could never be proven here. The fourth row is handled by
# DisableKeepAlives in health/health.go, which no script proves either, and that is
# stated.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-lompat}"
R="$DIR/root"; RT="$DIR/rt"

# CONT before anything else: a SIGTERM to a process that is still STOPped is never
# delivered, and the script would hang on `wait` until someone kills it by hand.
bersihkan() {
  kill -CONT "${RUNNER_PID:-0}" 2>/dev/null
  pkill -CONT -f "$R/daemons/" 2>/dev/null
  matikan_runner
  pkill -f "$R/daemons/" 2>/dev/null
}
trap bersihkan EXIT

siapkan_root "$R"
siapkan_rt "$RT"

klon_buntu() {
  mkdir -p "$R/daemons/$1"
  cp "$R/daemons/buntu/buntu" "$R/daemons/$1/$1"
  cp "$R/daemons/buntu/buntu.py" "$R/daemons/$1/buntu.py"
  chmod +x "$R/daemons/$1/$1"
}

# health type HTTP, not TCP. A listening socket still completes the TCP handshake even
# if its process is STOPped (the kernel services the backlog), so a TCP probe would
# SUCCEED during the freeze and this script would test nothing.
#
# failures: 1 is deliberate too. With the default threshold of 3, this script being green
# would mean "the threshold works", not "the jump detector works" — exactly the mistake
# recorded in CLAUDE.md §2b.
unit_lompat() {
  local slug="$1" port="$2" sehat_detik="$3"
  klon_buntu "$slug"
  unit_json "$R" "$slug" "$(cat <<JSON
{
  "program":["{SOURCE}/$slug"],
  "env":{"BUNTU_PORT":"$port","BUNTU_SEHAT_DETIK":"$sehat_detik"},
  "restart":"always",
  "backoff":{"min":"200ms","max":"400ms","factor":1},
  "crashloop":{"restarts":500,"window":"60s"},
  "health":{"type":"http","url":"http://127.0.0.1:$port/healthz",
            "interval":"2s","timeout":"1s","grace":"6s","on_fail":"restart","failures":1}
}
JSON
)"
}

# lompat serves throughout the test; its only failure is the one measured while frozen.
unit_lompat lompat "$((PORT_BUNTU + 10))" 3600

# COMPARISON CONTROL: frozen along, forgiven along, but really stops answering long
# AFTER everything has calmed down. It MUST be restarted.
#
# Without this control, an implementation that merely turns the health check off forever
# after the first jump would be perfectly green — and such a defect raises no error at
# all, only a stuck daemon that is never recovered.
unit_lompat lompat-mati "$((PORT_BUNTU + 11))" 32

for u in lompat lompat-mati; do
  "$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" "$u" > /dev/null 2>&1
done
nyalakan_runner "$R" "$RT" || exit 1

echo "== both units healthy first"
tunggu_status lompat running 20 || { echo "   FAIL  lompat never ran"; GAGAL=$((GAGAL+1)); }
tunggu_status lompat-mati running 20 || { echo "   FAIL  lompat-mati never ran"; GAGAL=$((GAGAL+1)); }
PID_L=$(pid_unit lompat)
PID_M=$(pid_unit lompat-mati)
lebih_dari "lompat pid" "$PID_L" 0

echo
echo "== freezing the runner AND its unit for 12 seconds"
# The runner is CONTed first so it gets to probe the unit while it is still frozen: the
# error becomes "context deadline exceeded", exactly the shape seen in production. The
# unit follows within the 6-second grace the runner re-applies after the jump, so the
# next probe finds it answering again.
kill -STOP "$RUNNER_PID" "$PID_L" "$PID_M"
sleep 12
kill -CONT "$RUNNER_PID"
sleep 2
kill -CONT "$PID_L" "$PID_M"
sleep 8

echo
echo "== a healthy unit is not killed by a probe with impossible spacing"
cek "lompat was never restarted" "$(restart_unit lompat)" "0"
cek "lompat pid unchanged" "$(pid_unit lompat)" "$PID_L"
cek "lompat declared healthy again" "$(status_unit lompat)" "running"

# Proof that what saved it really is the jump detector, not the coincidence that no
# probe failed at all. With failures:1, an unforgiven failure WILL kill it.
# diampuni PASTI membunuhnya.
LOG_L=$(cat "$R/storage/logs/drunner/lompat-error.log" 2>/dev/null)
memuat "the probe with impossible spacing was skipped" "$LOG_L" "SKIPPED"
memuat "the spacing figure is recorded too" "$LOG_L" "schedule 2s"

echo
echo "== CONTROL: forgiveness is bounded — a truly stuck unit is still recovered"
# lompat-mati stops answering at second 32, long after the re-applied 6-second grace
# ends.
for _ in $(seq 1 40); do
  [ "$(restart_unit lompat-mati)" != "0" ] && break
  sleep 1
done
lebih_dari "lompat-mati was restarted" "$(restart_unit lompat-mati)" "0"
LOG_M=$(cat "$R/storage/logs/drunner/lompat-mati-error.log" 2>/dev/null)
memuat "the cause is health, not a dead process" "$LOG_M" "still alive"

ringkas_hasil
