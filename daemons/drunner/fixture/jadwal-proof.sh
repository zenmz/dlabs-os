#!/usr/bin/env bash
#
# CLAIM: a `type: oneshot` unit really runs according to its `schedule`, the `overlap`
# policy really governs overlap, `timeout` really kills a stuck run TOGETHER WITH its
# children, and none of that drags in the restart policy of service units.
#
# WHY THE PROOF IS NOT TRIVIAL. Almost every claim above has a twin that is green for
# the wrong reason:
#
#   - "fires repeatedly" is also green if the unit is run like a service and restarted
#     over and over by the restart policy. The control: a oneshot that finishes must not
#     fire again until its schedule arrives, and its service twin MUST fire again at
#     once.
#   - "overlap=skip skips runs" is also green if the scheduler never triggers anything
#     at all. The control: the overlap=parallel twin with the same schedule and duration
#     must produce FAR more runs.
#   - "timeout kills a stuck run" is also green if the child never survives its parent's
#     death anyway — as with stop-group-proof.sh, what is proven first is that the
#     fixture really is dangerous.
# WHAT CANNOT BE PROVEN HERE, and therefore lives in schedule/schedule_test.go:
# suppression of ticks that lag while the machine sleeps. `kill -STOP` freezes the
# process without freezing the wall clock, so it is no imitation of a sleeping machine,
# and a script pretending to prove it would be green without testing anything.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-jadwal}"
R="$DIR/root"; RT="$DIR/rt"
H="$DIR/hitung"

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"; siapkan_rt "$RT"
rm -rf "$H"; mkdir -p "$H"

# Every unit uses the same program; only the policy differs. That is deliberate: the
# behavioural difference measured below must come from the policy, not from a program
# that happens to differ.
prog() { echo "[\"$R/daemons/hitung/hitung\"]"; }

unit_json "$R" cepat "{
  \"program\": $(prog), \"type\": \"oneshot\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/cepat\"},
  \"schedule\": {\"every\": \"2s\", \"timeout\": \"30s\"}
}"

# CONTROL 1: the enabled:false twin. If it fires too, what is measured above is not
# scheduling but something that runs every unit.
unit_json "$R" padam "{
  \"program\": $(prog), \"type\": \"oneshot\", \"enabled\": false,
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/padam\"},
  \"schedule\": {\"every\": \"2s\"}
}"

# overlap: each run lives 6 seconds, scheduled every 2 seconds.
unit_json "$R" lewat "{
  \"program\": $(prog), \"type\": \"oneshot\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/lewat\", \"DRUNNER_UJI_LAMBAT\": \"6\"},
  \"schedule\": {\"every\": \"2s\", \"overlap\": \"skip\", \"timeout\": \"60s\"}
}"
unit_json "$R" antre "{
  \"program\": $(prog), \"type\": \"oneshot\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/antre\", \"DRUNNER_UJI_LAMBAT\": \"6\"},
  \"schedule\": {\"every\": \"2s\", \"overlap\": \"queue\", \"timeout\": \"60s\"}
}"
unit_json "$R" barengan "{
  \"program\": $(prog), \"type\": \"oneshot\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/barengan\", \"DRUNNER_UJI_LAMBAT\": \"6\"},
  \"schedule\": {\"every\": \"2s\", \"overlap\": \"parallel\", \"timeout\": \"60s\"}
}"

# deadline: a spawning unit with a short deadline. The child holds a marker pgrep can
# find.
unit_json "$R" tercekik "{
  \"program\": [\"$R/daemons/beranak/beranak\"], \"type\": \"oneshot\",
  \"schedule\": {\"every\": \"3600s\", \"timeout\": \"3s\"}
}"

# CONTROL 3: the twin with a long deadline. It must NOT die.
unit_json "$R" lapang "{
  \"program\": [\"$R/daemons/beranak/beranak\"], \"type\": \"oneshot\",
  \"schedule\": {\"every\": \"3600s\", \"timeout\": \"600s\"}
}"

# CONTROL 2: a service unit with the exact same program. It MUST fire repeatedly
# through the restart policy, not through the schedule.
unit_json "$R" abadi "{
  \"program\": $(prog), \"type\": \"service\", \"restart\": \"always\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/abadi\"},
  \"backoff\": {\"min\": \"1s\", \"max\": \"1s\"},
  \"crashloop\": {\"restarts\": 500, \"window\": \"60s\"}
}"

unit_json "$R" sekali "{
  \"program\": $(prog), \"type\": \"oneshot\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/sekali\", \"DRUNNER_UJI_KODE\": \"3\"},
  \"schedule\": {\"every\": \"3600s\"}
}"

nyalakan_runner "$R" "$RT" || exit 1

# A file that does not exist yet = zero runs, not an error. Letting wc write to stderr
# makes the script output read like a failure when zero is the right answer.
hitung_baris_atau_nol() {
  [ -f "$H/$1" ] || { echo 0; return; }
  wc -l < "$H/$1" | tr -d ' '
}

echo "== a oneshot unit fires on its schedule, with no command at all"
sleep 9
N_CEPAT=$(hitung_baris_atau_nol cepat)
lebih_dari "every:2s unit fires repeatedly within 9 seconds" "$N_CEPAT" 2

echo "== CONTROL 1: enabled:false never fires"
cek "the disabled unit produced no run at all" "$(hitung_baris_atau_nol padam)" "0"
cek "disabled unit status" "$(status_unit padam)" "disabled"

echo "== status reports it as scheduled, not dead"
cek "scheduled unit status" "$(status_unit cepat)" "scheduled"
BERIKUT=$(api GET /units/cepat | python3 -c 'import json,sys; print(json.load(sys.stdin).get("berikutnya_unix",0))')
lebih_dari "next fire is reported" "$BERIKUT" 0

echo "== CONTROL 2: a finished oneshot is NOT restarted; its service twin is"
# Both run the same program and both exit immediately. Only the type differs, so the
# difference in run count below can come from nothing but the policy under test.
N_ABADI=$(hitung_baris_atau_nol abadi)
lebih_dari "restart:always service unit fires repeatedly" "$N_ABADI" 2
N_SEKALI=$(hitung_baris_atau_nol sekali)
cek "oneshot unit scheduled hourly fired exactly once? (not yet, its schedule has not arrived)" "$N_SEKALI" "0"

echo "== a manual run starts now, and does NOT shift the schedule"
SEBELUM=$(api GET /units/sekali | python3 -c 'import json,sys; print(json.load(sys.stdin)["berikutnya_unix"])')
api POST /units/sekali/run >/dev/null
for _ in $(seq 1 40); do
  [ "$(hitung_baris_atau_nol sekali)" -ge 1 ] && break
  sleep 0.25
done
cek "manual run started the unit" "$(hitung_baris_atau_nol sekali)" "1"
SESUDAH=$(api GET /units/sekali | python3 -c 'import json,sys; print(json.load(sys.stdin)["berikutnya_unix"])')
cek "next schedule not shifted by the manual run" "$SESUDAH" "$SEBELUM"

echo "== the run's exit code is recorded in the history"
KODE=$(api GET /units/sekali/riwayat | python3 -c '
import json,sys
r=[x for x in json.load(sys.stdin)["riwayat"] if x.get("selesai_unix")]
print(r[0].get("kode") if r else "empty")')
cek "exit code 3 recorded" "$KODE" "3"
KODE0=$(api GET /units/cepat/riwayat | python3 -c '
import json,sys
r=[x for x in json.load(sys.stdin)["riwayat"] if x.get("selesai_unix")]
print(r[0].get("kode") if r else "empty")')
cek "CONTROL: exit code 0 is recorded too, not only failures" "$KODE0" "0"

echo "== the deadline kills a stuck run TOGETHER WITH its children"
# First prove the fixture really is dangerous: the spawning parent exits cleanly on TERM
# without killing its child (see stop-group-proof.sh). If the child never survives
# anyway, what is green below is not the safeguard.
api POST /units/tercekik/run >/dev/null
sleep 1
ANAK_AWAL=$(pgrep -f "DRUNNER_ANAK_PENANDA" | wc -l | tr -d ' ')
lebih_dari "the child really was born (test precondition)" "$ANAK_AWAL" 0
sleep 6
ANAK_AKHIR=$(pgrep -f "DRUNNER_ANAK_PENANDA" | wc -l | tr -d ' ')
cek "child died when the deadline was exceeded" "$ANAK_AKHIR" "0"
SEBAB=$(api GET /units/tercekik | python3 -c 'import json,sys; print(json.load(sys.stdin).get("run_terakhir",{}).get("sebab",""))')
memuat "the cause is stated, not just the death" "$SEBAB" "deadline"

echo "== CONTROL 3: a long deadline does NOT kill anything"
api POST /units/lapang/run >/dev/null
sleep 1
ANAK_LAPANG=$(pgrep -f "DRUNNER_ANAK_PENANDA" | wc -l | tr -d ' ')
lebih_dari "child of the long-deadline unit was born" "$ANAK_LAPANG" 0
sleep 6
cek "child of the long-deadline unit is still alive" \
    "$(pgrep -f "DRUNNER_ANAK_PENANDA" | wc -l | tr -d ' ' | awk '{print ($1>0)?"hidup":"mati"}')" "hidup"
pkill -f "DRUNNER_ANAK_PENANDA" 2>/dev/null
api POST /units/lapang/stop >/dev/null

echo "== overlap: skip skips ticks, parallel does not"
# Both are scheduled every 2 seconds with runs that live 6 seconds. skip produces about
# one run per 6 seconds; parallel about one per 2 seconds.
sleep 14
N_LEWAT=$(hitung_baris_atau_nol lewat)
N_BARENG=$(hitung_baris_atau_nol barengan)
echo "   (skip=$N_LEWAT, parallel=$N_BARENG)"
lebih_dari "overlap=parallel produces far more than skip" "$N_BARENG" "$((N_LEWAT * 2))"
kurang_dari "overlap=skip really skips ticks" "$N_LEWAT" "$((N_BARENG))"
memuat "the skip is REPORTED, not kept quiet" \
    "$(cat "$R/storage/logs/drunner/lewat.log" 2>/dev/null)" "skipped"

# overlap=queue holds ONE, the rest are dropped. An unbounded queue would pile up
# forever on a unit whose every run takes longer than its schedule, and that pile could
# never drain. What is dropped must be readable in the log — a limit that is not
# reported cannot be told apart from a limit that does not exist.
LOG_ANTRE=$(cat "$R/storage/logs/drunner/antre.log" 2>/dev/null)
memuat "overlap=queue records what is queued" "$LOG_ANTRE" "queued"
memuat "overlap=queue records what is DROPPED because the queue is full" "$LOG_ANTRE" "dropped"
kurang_dari "overlap=queue does not pile up like parallel" \
    "$(hitung_baris_atau_nol antre)" "$N_BARENG"

echo "== stop withdraws its scheduling; start installs it again"
api POST /units/cepat/stop >/dev/null
cek "status after stop" "$(status_unit cepat)" "disabled"
SEBELUM_STOP=$(hitung_baris_atau_nol cepat)
sleep 7
cek "a stopped unit does not fire again" "$(hitung_baris_atau_nol cepat)" "$SEBELUM_STOP"

api POST /units/cepat/start >/dev/null
tunggu_status cepat scheduled 5 >/dev/null
sleep 7
lebih_dari "start schedules it again" "$(hitung_baris_atau_nol cepat)" "$SEBELUM_STOP"

echo "== a unit that vanishes from the manifests stops being scheduled"
rm -f "$R/daemons/drunner/units.d/cepat.json"
sleep 8
SETELAH_HAPUS=$(hitung_baris_atau_nol cepat)
sleep 7
cek "a deleted dropin stops firing" "$(hitung_baris_atau_nol cepat)" "$SETELAH_HAPUS"

ringkas_hasil
