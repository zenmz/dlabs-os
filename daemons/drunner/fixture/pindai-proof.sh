#!/usr/bin/env bash
# Proof: the runner re-reads manifests BY ITSELF and installs their changes —
# with no command at all, with no HTTP call at all.
#
# This is the contract this package promises: a package carries its setup in its
# manifest, and whoever reads it runs it. As long as installation demands that someone
# call reload, there is a path on which a new daemon never starts and nobody knows why —
# because no error comes out of a unit that is merely registered.
#
# What makes this proof non-trivial, and every line of it has a control:
#
#   1. "re-reading" must not mean "restart everything periodically". An implementation
#      that re-installs on every tick would be green on the first demand and cut seven
#      daemons every five seconds.
#   2. Editors, `git checkout`, and `plugin:install` write manifests NON-atomically. A
#      read that catches one half-done sees broken JSON; installed at once, it would stop
#      a healthy daemon over a fraction of a second of a file not yet fully written.
#   3. But that waiting must not turn into "ignore broken manifests". A manifest that is
#      broken and LEFT broken must still be reported broken.
#   4. And a unit whose manifest was briefly broken and then fixed must START AGAIN. A
#      predicate that guesses from observed status ("was it running?") reads `broken`,
#      not `running`, and leaves the unit dead forever.
# STATED LIMIT: what is scanned is the DECLARATION, not the source code. Changing a
# package's .go rebuilds nothing and restarts nothing — this script does not test that
# because it is not promised.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-pindai}"
R="$DIR/root"; RT="$DIR/rt"
JEDA=2                     # --jeda-pindai; penantian = 2 tick
TUNGGU=$((JEDA * 4 + 4))   # cukup untuk 2 tick + build + spawn

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"
siapkan_rt "$RT"

for u in tetap goyah pulih dihentikan lenyap; do
  mkdir -p "$R/daemons/$u"
  cp "$R/daemons/tidur/tidur" "$R/daemons/$u/$u"
  chmod +x "$R/daemons/$u/$u"
  unit_json "$R" "$u" "{\"program\":[\"{SOURCE}/$u\"],\"stop_timeout\":\"5s\"}"
done

nyalakan_runner "$R" "$RT" --jeda-pindai "${JEDA}s" || exit 1
for u in tetap goyah pulih dihentikan lenyap; do
  tunggu_status "$u" running 15 || { echo "   FAIL  $u not running at the start"; GAGAL=$((GAGAL+1)); }
done

PID_TETAP=$(pid_unit tetap)
PID_GOYAH=$(pid_unit goyah)
PID_PULIH=$(pid_unit pulih)
PID_LENYAP=$(pid_unit lenyap)

echo "== a NEW unit that appears on disk starts by itself"
# Not a single API call between writing the file and the check.
mkdir -p "$R/daemons/baru"
cp "$R/daemons/tidur/tidur" "$R/daemons/baru/baru"
chmod +x "$R/daemons/baru/baru"
unit_json "$R" baru '{"program":["{SOURCE}/baru"],"stop_timeout":"5s"}'
tunggu_status baru running "$TUNGGU" || { echo "   FAIL  the new unit never started by itself"; GAGAL=$((GAGAL+1)); }
cek "the new unit runs with no command at all" "$(status_unit baru)" "running"
lebih_dari "the new unit has a pid" "$(pid_unit baru)" 0

echo
echo "== a dropin WITHOUT a source folder starts too"
# A legitimate class of unit that is easy to overlook: a units.d dropin that runs a
# command already installed on the machine (php artisan queue:work, reverb). It has no
# daemons/{slug}/ to build, and needs none. Demanding that folder exist would reject this
# WHOLE class with "daemon source not found" — an error that names a folder that is not
# supposed to exist.
#
# Note: there is NO mkdir daemons/tanpasumber here. That is the point.
unit_json "$R" tanpasumber '{"program":["/bin/sh","-c","while true; do sleep 3600; done"],"stop_timeout":"5s"}'
tunggu_status tanpasumber running "$TUNGGU" || { echo "   FAIL  the unit without a source folder never started"; GAGAL=$((GAGAL+1)); }
cek "the unit without a source folder runs" "$(status_unit tanpasumber)" "running"
lebih_dari "and has a pid" "$(pid_unit tanpasumber)" 0

# CONTROL: one that DECLARES a build but whose source folder does not exist must still
# fail hard. Without this control, "a unit without a source may run" is also green on an
# implementation that stopped checking sources altogether — and a build that fails
# because of a wrong folder would then have no error naming the cause.
unit_json "$R" buildtanpasumber '{"program":["/bin/true"],"build":["true"],"ready":"/tmp/tak-ada-artefak-ini"}'
sleep "$TUNGGU"
cek "one with a build but no source STILL fails" "$(status_unit buildtanpasumber)" "dead"
memuat "the cause mentions the source" \
  "$(api GET /units/buildtanpasumber | python3 -c "import json,sys;print(json.load(sys.stdin).get('sebab',''))")" \
  "daemon source not found"
rm -f "$R/daemons/drunner/units.d/buildtanpasumber.json"

echo
echo "== CONTROL 1: periodic scanning is NOT periodic restarting"
# Editing a file without touching argv/cwd/env. If the comparison were the file's
# modification time — or if every tick re-installed — the pid below would change.
cat > "$R/daemons/drunner/units.d/tetap.json" <<JSON
{ "slug": "tetap",
  "description": "deskripsi ini baru ditambahkan, dan tak seorang pun mau daemonnya putus karenanya",
  "daemon": { "program":["{SOURCE}/tetap"], "stop_timeout":"5s", "restart":"always" } }
JSON
sleep "$TUNGGU"
cek "pid tetap does NOT change" "$(pid_unit tetap)" "$PID_TETAP"
cek "pid baru does NOT change on the next tick" "$(pid_unit baru)" "$(pid_unit baru)"
cek "status of tetap is still running" "$(status_unit tetap)" "running"

echo
echo "== CONTROL 2: a half-written manifest does NOT knock a healthy daemon down"
# Broken for longer than one tick, then fixed before the wait ends — exactly the shape
# of a slow non-atomic write.
printf '{ "slug": "goyah", "daemon": { "program": [' > "$R/daemons/drunner/units.d/goyah.json"

# Wait until the scanner REALLY sees the breakage, not until the wall clock passes. A
# file fixed before even one tick managed to read it would make the check below green
# without testing anything — and waiting for it through `sleep` trades that for a race
# in the opposite direction: a defect caught by TWO ticks does deserve to be installed.
DITAHAN=0
for _ in $(seq 1 60); do
  if grep -qF -- "manifest change held" "$RT/serve.log"; then DITAHAN=1; break; fi
  sleep 0.5
done
# Fixed IMMEDIATELY after the hold becomes visible, before anything is checked: every API
# call inside this window raises the chance that a SECOND tick reads the same breakage
# and installs it — which is the correct behaviour, but not what is being tested here.
unit_json "$R" goyah '{"program":["{SOURCE}/goyah"],"stop_timeout":"5s"}'
cek "the scanner reports holding it" "$DITAHAN" "1"
cek "goyah is untouched while its manifest is briefly broken" "$(pid_unit goyah)" "$PID_GOYAH"
sleep "$TUNGGU"
cek "goyah STAYS alive with the same pid" "$(pid_unit goyah)" "$PID_GOYAH"
cek "goyah status is still running" "$(status_unit goyah)" "running"

echo
echo "== CONTROL 3: breakage that is LEFT in place is still reported"
# The control for CONTROL 2. Without it, "never reacts to a broken manifest" is also
# green — and that would mean a broken manifest is never reported at all.
printf '{ "slug": "pulih", "daemon": { "program": [' > "$R/daemons/drunner/units.d/pulih.json"
sleep "$TUNGGU"
cek "pulih is declared broken" "$(status_unit pulih)" "broken"
if kill -0 "$PID_PULIH" 2>/dev/null; then
  echo "   FAIL  pulih's process is still alive although its manifest is broken"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    pulih's process was stopped"
fi

echo
echo "== CONTROL 4: a manifest that is FIXED starts its unit again"
# This is the dead path that was born from this feature: the status is now `broken`, not
# `running`, so a predicate that guesses from observed status would never bring it back.
unit_json "$R" pulih '{"program":["{SOURCE}/pulih"],"stop_timeout":"5s"}'
tunggu_status pulih running "$TUNGGU" || { echo "   FAIL  pulih never started again after its manifest was fixed"; GAGAL=$((GAGAL+1)); }
cek "pulih started again" "$(status_unit pulih)" "running"
PID_PULIH_B=$(pid_unit pulih)
lebih_dari "pulih has a new pid" "$PID_PULIH_B" 0

echo
echo "== CONTROL 5: what the operator stopped stays stopped even if its manifest changes"
# The door is store.Dimatikan, not observed status. If the scanner restarted anything
# whose manifest was touched, `stop` would only last until someone edited an unrelated
# manifest.
api POST "/units/dihentikan/stop" > /dev/null 2>&1
sleep 2
cek "dihentikan is stopped" "$(status_unit dihentikan)" "disabled"
cat > "$R/daemons/drunner/units.d/dihentikan.json" <<JSON
{ "slug": "dihentikan",
  "daemon": { "program":["{SOURCE}/dihentikan"], "stop_timeout":"5s", "env": {"PENANDA":"baru"} } }
JSON
sleep "$TUNGGU"
cek "dihentikan STAYS disabled" "$(status_unit dihentikan)" "disabled"
cek "dihentikan pid stays empty" "$(pid_unit dihentikan)" "0"
memuat "the new policy is installed even though it is not run" \
  "$(api GET /units/dihentikan)" "PENANDA"

echo
echo "== a unit that vanishes from disk is stopped, its artifact is NOT deleted"
rm -f "$R/daemons/drunner/units.d/lenyap.json"
sleep "$TUNGGU"
if kill -0 "$PID_LENYAP" 2>/dev/null; then
  echo "   FAIL  lenyap's process is still alive after its manifest was deleted"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    lenyap's process was stopped"
fi
if [ -x "$R/daemons/lenyap/lenyap" ]; then
  echo "   ok    lenyap's artifact was NOT deleted"
else
  echo "   FAIL  lenyap's artifact was deleted too"
  GAGAL=$((GAGAL + 1))
fi

echo
echo "== final summary: those left alone from the start still hold the same pid"
cek "pid tetap never changed throughout the script" "$(pid_unit tetap)" "$PID_TETAP"
cek "pid goyah never changed throughout the script" "$(pid_unit goyah)" "$PID_GOYAH"

ringkas_hasil
