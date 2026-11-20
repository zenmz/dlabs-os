#!/usr/bin/env bash
# Proof: a unit that is ALIVE but stops answering is still recovered.
#
# This is the failure class launchd cannot see at all. The process exists, so from the
# outside it is healthy: `launchctl list` shows it, KeepAlive does not trigger, and not a
# single number changes. Six manifests in this repo have written a `health` field for a
# long time and until now not one line read it — so that promise was never kept.
#
# STATED LIMIT: what is proven is that the endpoint stops answering and then the unit is
# restarted. A health check cannot prove a unit does its work correctly; it only knows
# the door is still open.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-sehat}"
R="$DIR/root"; RT="$DIR/rt"

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"
siapkan_rt "$RT"

# buntu answers for 4 seconds then closes its listener WITHOUT dying.
unit_json "$R" buntu "$(cat <<JSON
{
  "program":["{SOURCE}/buntu"],
  "env":{"BUNTU_PORT":"$PORT_BUNTU","BUNTU_SEHAT_DETIK":"4"},
  "restart":"always",
  "backoff":{"min":"200ms","max":"400ms","factor":1},
  "crashloop":{"restarts":500,"window":"60s"},
  "health":{"type":"tcp","addr":"127.0.0.1:$PORT_BUNTU",
            "interval":"2s","timeout":"1s","grace":"2s","on_fail":"restart"}
}
JSON
)"

# klon_buntu <slug> — the buntu fixture unit under another name.
klon_buntu() {
  mkdir -p "$R/daemons/$1"
  cp "$R/daemons/buntu/buntu" "$R/daemons/$1/$1"
  cp "$R/daemons/buntu/buntu.py" "$R/daemons/$1/buntu.py"
  chmod +x "$R/daemons/$1/$1"
}

# CONTROL: the exact same unit, only its grace spans the whole test.
# Without it, "the buntu unit is restarted" is also green on an implementation that
# restarts anything every interval — and a grace that does not apply means every daemon
# that needs time to wake up would be killed before it gets ready.
klon_buntu buntu-tenggang
unit_json "$R" buntu-tenggang "$(cat <<JSON
{
  "program":["{SOURCE}/buntu-tenggang"],
  "env":{"BUNTU_PORT":"$((PORT_BUNTU + 1))","BUNTU_SEHAT_DETIK":"4"},
  "restart":"always",
  "health":{"type":"tcp","addr":"127.0.0.1:$((PORT_BUNTU + 1))",
            "interval":"2s","timeout":"1s","grace":"120s","on_fail":"restart"}
}
JSON
)"

# TEMPORARILY stuck: stops answering for 3 seconds then serves again. With the default
# threshold of 3 and a 2 second interval, the streak is never reached — this unit must
# NOT be touched. This is the shape a machine that has just woken from sleep takes.
klon_buntu buntu-pulih
unit_json "$R" buntu-pulih "$(cat <<JSON
{
  "program":["{SOURCE}/buntu-pulih"],
  "env":{"BUNTU_PORT":"$((PORT_BUNTU + 2))","BUNTU_SEHAT_DETIK":"4","BUNTU_PULIH_DETIK":"3"},
  "restart":"always",
  "backoff":{"min":"200ms","max":"400ms","factor":1},
  "crashloop":{"restarts":500,"window":"60s"},
  "health":{"type":"tcp","addr":"127.0.0.1:$((PORT_BUNTU + 2))",
            "interval":"2s","timeout":"1s","grace":"2s","on_fail":"restart"}
}
JSON
)"

# COMPARISON CONTROL: exactly identical to buntu-pulih, only its threshold is 1.
# It MUST be restarted. Without it, "buntu-pulih is not restarted" is also green on an
# implementation whose health check silently stopped running altogether — with this
# pair, the only difference between the survivor and the killed one is the threshold.
klon_buntu buntu-pulih-ambang1
unit_json "$R" buntu-pulih-ambang1 "$(cat <<JSON
{
  "program":["{SOURCE}/buntu-pulih-ambang1"],
  "env":{"BUNTU_PORT":"$((PORT_BUNTU + 3))","BUNTU_SEHAT_DETIK":"4","BUNTU_PULIH_DETIK":"3"},
  "restart":"always",
  "backoff":{"min":"200ms","max":"400ms","factor":1},
  "crashloop":{"restarts":500,"window":"60s"},
  "health":{"type":"tcp","addr":"127.0.0.1:$((PORT_BUNTU + 3))",
            "interval":"2s","timeout":"1s","grace":"2s","on_fail":"restart","failures":1}
}
JSON
)"

for u in buntu buntu-tenggang buntu-pulih buntu-pulih-ambang1; do
  "$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" "$u" > /dev/null 2>&1
done
nyalakan_runner "$R" "$RT" || exit 1

echo "== healthy units first"
tunggu_status buntu running 15 || { echo "   FAIL  buntu never ran"; GAGAL=$((GAGAL+1)); }
PID_AWAL=$(pid_unit buntu)
tunggu_status buntu-pulih running 15 || { echo "   FAIL  buntu-pulih never ran"; GAGAL=$((GAGAL+1)); }
PID_PULIH_AWAL=$(pid_unit buntu-pulih)
lebih_dari "initial pid" "$PID_AWAL" 0
N_AWAL=$(restart_unit buntu)

echo
echo "== after it stops answering: recovered even though the PID is alive"
# 4 seconds of healthy window + grace + 3 check rounds @2s, and for the recovering
# unit: 3 seconds stuck then serving again.
sleep 20
N_SESUDAH=$(restart_unit buntu)
lebih_dari "unit restarted" "$N_SESUDAH" "$N_AWAL"

PID_SESUDAH=$(pid_unit buntu)
if [ "$PID_SESUDAH" = "$PID_AWAL" ]; then
  echo "   FAIL  pid unchanged ($PID_AWAL) — the buntu unit was never really replaced"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    pid changed ($PID_AWAL -> $PID_SESUDAH)"
fi

LOG=$(cat "$R/storage/logs/drunner/buntu-error.log" 2>/dev/null)
memuat "the cause names health, not 'process died'" "$LOG" "health"
memuat "it is stated that the process was still alive when stopped" "$LOG" "still alive"

echo
echo "== CONTROL: within the grace, a unit that has not answered yet is NOT killed"
PID_T1=$(pid_unit buntu-tenggang)
sleep 3
ST=$(status_unit buntu-tenggang)
NT=$(restart_unit buntu-tenggang)
PID_T2=$(pid_unit buntu-tenggang)

# "starting", not "running": while the grace has not passed, its health is genuinely
# NOT yet proven, and admitting that is more honest than reporting "running" for
# something nobody has checked. What this control demands is not the label, but that
# the process is left alone.
cek "buntu-tenggang not yet declared healthy (still in grace)" "$ST" "starting"
cek "buntu-tenggang was never restarted" "$NT" "0"
cek "buntu-tenggang pid unchanged" "$PID_T2" "$PID_T1"

echo
echo "== a unit that RECOVERS before the threshold is not killed"
cek "buntu-pulih was never restarted" "$(restart_unit buntu-pulih)" "0"
cek "buntu-pulih declared healthy again" "$(status_unit buntu-pulih)" "running"
cek "buntu-pulih pid unchanged" "$(pid_unit buntu-pulih)" "$PID_PULIH_AWAL"

# What slips through most easily without this: zero probes happen to land in the dead
# window, and "not restarted" turns into a green that proves nothing. The proof that a
# failure REALLY happened is taken from the log — once sehatKata returns to "ok", no
# other trace is left to check.
LOG_P=$(cat "$R/storage/logs/drunner/buntu-pulih-error.log" 2>/dev/null)
memuat "a sub-threshold failure really happened" "$LOG_P" "1/3"
memuat "the unit was left running, not stopped" "$LOG_P" "unit left running"
memuat "the recovery is stated" "$LOG_P" "recovered after"

echo
echo "== CONTROL: the exact same unit with threshold 1 IS killed"
lebih_dari "buntu-pulih-ambang1 restarted" "$(restart_unit buntu-pulih-ambang1)" "0"

ringkas_hasil
