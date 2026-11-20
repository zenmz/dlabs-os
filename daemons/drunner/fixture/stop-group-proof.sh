#!/usr/bin/env bash
# Proof: stopping a unit means stopping its WHOLE process tree, and a unit that ignores
# SIGTERM still stops — it does not hang.
#
# Why this is proven first: the dangerous shape is not invented. The ai-chat manifest in
# this repo runs /bin/sh -c "rm -f …; exec …", and DWebEnv's per-project processes are
# wrapped in /bin/zsh -lc '<nvm init>; …'. Killing the wrapper's PID leaves its child
# alive — still holding a port or socket — and the next spawn fails to bind. The symptom
# reads like "this daemon is broken", not like "the old one has not died yet".

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-stopgroup}"
R="$DIR/root"; RT="$DIR/rt"
PENANDA=DRUNNER_ANAK_PENANDA

bersih() { matikan_runner; pkill -f "$PENANDA" 2>/dev/null; }
trap bersih EXIT

anak_hidup() { pgrep -f "$PENANDA" 2>/dev/null | wc -l | tr -d ' '; }

siapkan_root "$R"
siapkan_rt "$RT"
unit_json "$R" beranak '{"program":["{SOURCE}/beranak"],"stop_timeout":"5s"}'
unit_json "$R" bandel  '{"program":["{SOURCE}/bandel"],"stop_timeout":"3s"}'

echo "== CONTROL: the fixture really is dangerous"
# Without this part, "the child dies too" could pass simply because the child never
# survives its parent's death anyway — and what is tested is then not the safeguard.
pkill -f "$PENANDA" 2>/dev/null; sleep 0.3
"$R/daemons/beranak/beranak" > "$DIR/kontrol.log" 2>&1 &
KONTROL=$!
sleep 1
cek "child alive after the control parent started" "$(anak_hidup)" "1"
kill -TERM "$KONTROL" 2>/dev/null
wait "$KONTROL" 2>/dev/null
sleep 0.5
cek "child STILL alive after only the parent is TERMed (this is the danger)" "$(anak_hidup)" "1"
pkill -f "$PENANDA" 2>/dev/null; sleep 0.3
cek "control child cleaned up" "$(anak_hidup)" "0"

echo
echo "== runner: the child dies too"
nyalakan_runner "$R" "$RT" || exit 1
"$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" beranak > "$DIR/ambil.log" 2>&1
tunggu_status beranak running 10 || { echo "   FAIL  beranak never ran"; cat "$DIR/ambil.log"; GAGAL=$((GAGAL+1)); }
sleep 1
cek "child alive while the unit runs" "$(anak_hidup)" "1"

api POST "/units/beranak/stop" > /dev/null
sleep 1
cek "status after stop" "$(status_unit beranak)" "disabled"
cek "child DIES after the unit is stopped" "$(anak_hidup)" "0"

echo
echo "== stubborn unit: escalates to SIGKILL, does not hang"
"$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" bandel > /dev/null 2>&1
tunggu_status bandel running 10 || { echo "   FAIL  bandel never ran"; GAGAL=$((GAGAL+1)); }
PID_BANDEL=$(pid_unit bandel)
lebih_dari "bandel pid" "$PID_BANDEL" 0

MULAI=$(date +%s)
api POST "/units/bandel/stop" > /dev/null
SELESAI=$(date +%s)
LAMA=$((SELESAI - MULAI))

# Two sides, and both are needed: too fast means the escalation never waited for the
# gentle signal to work; too slow means it hangs.
lebih_dari "time to stop (seconds)" "$LAMA" 2
kurang_dari "time to stop (seconds)" "$LAMA" 15

sleep 0.5
if kill -0 "$PID_BANDEL" 2>/dev/null; then
  echo "   FAIL  stubborn process $PID_BANDEL is STILL alive after stop"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    stubborn process is really gone"
fi

LOGB=$(cat "$R/storage/logs/drunner/bandel-error.log" 2>/dev/null)
memuat "escalation to SIGKILL is recorded, not kept quiet" "$LOGB" "SIGKILL"

ringkas_hasil
