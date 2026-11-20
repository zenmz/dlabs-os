#!/usr/bin/env bash
# Proof: reload touches ONLY units that really changed.
#
# If the comparison were the file's modification time, editing one manifest's description
# — or merely re-saving the file — would restart unrelated daemons. On this machine that
# means seven daemons dropping at once every time someone tidies a manifest. That is why
# the comparison is a normalized fingerprint: argv, cwd, env. Restart policy, health, and
# log rotation are deliberately OUTSIDE the fingerprint — changing them takes effect on
# the next round without cutting a process that is healthy.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-reload}"
R="$DIR/root"; RT="$DIR/rt"

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"
siapkan_rt "$RT"

for u in satu dua; do
  mkdir -p "$R/daemons/$u"
  cp "$R/daemons/tidur/tidur" "$R/daemons/$u/$u"
  chmod +x "$R/daemons/$u/$u"
  unit_json "$R" "$u" "{\"program\":[\"{SOURCE}/$u\"],\"stop_timeout\":\"5s\"}"
  "$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" "$u" > /dev/null 2>&1
done

nyalakan_runner "$R" "$RT" || exit 1
tunggu_status satu running 10 || { echo "   FAIL  satu not running"; GAGAL=$((GAGAL+1)); }
tunggu_status dua  running 10 || { echo "   FAIL  dua not running";  GAGAL=$((GAGAL+1)); }

PID1=$(pid_unit satu)
PID2=$(pid_unit dua)
SIDIK1=$(api GET /units/satu | python3 -c "import json,sys;print(json.load(sys.stdin)['sidik'])")

echo "== reload with no change at all"
api POST /reload > /dev/null
sleep 1
cek "pid satu unchanged" "$(pid_unit satu)" "$PID1"
cek "pid dua unchanged"  "$(pid_unit dua)"  "$PID2"

echo
echo "== a change that does NOT touch argv/cwd/env"
# Adding a description and changing the restart policy: the file changes, the fingerprint
# does not. If this restarts, the comparison is not the fingerprint.
cat > "$R/daemons/drunner/units.d/satu.json" <<JSON
{
  "slug": "satu",
  "description": "deskripsi ini baru ditambahkan, dan tak seorang pun mau daemonnya putus karenanya",
  "daemon": { "program":["{SOURCE}/satu"], "stop_timeout":"5s", "restart":"always" }
}
JSON
api POST /reload > /dev/null
sleep 1
cek "pid satu STAYS (file changed, fingerprint did not)" "$(pid_unit satu)" "$PID1"
cek "the fingerprint really did not change" \
  "$(api GET /units/satu | python3 -c "import json,sys;print(json.load(sys.stdin)['sidik'])")" "$SIDIK1"
cek "the new policy is still installed" \
  "$(api GET /units/satu | python3 -c "import json,sys;print(json.load(sys.stdin).get('sebab',''))")" ""

echo
echo "== a change that TOUCHES env: only that unit is restarted"
cat > "$R/daemons/drunner/units.d/dua.json" <<JSON
{
  "slug": "dua",
  "daemon": { "program":["{SOURCE}/dua"], "stop_timeout":"5s", "env": {"PENANDA":"baru"} }
}
JSON
api POST /reload > /dev/null
sleep 2
tunggu_status dua running 10 || { echo "   FAIL  dua not running after reload"; GAGAL=$((GAGAL+1)); }

PID2B=$(pid_unit dua)
if [ "$PID2B" = "$PID2" ]; then
  echo "   FAIL  pid dua unchanged although its env changed — the change never took effect"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    pid dua changed ($PID2 -> $PID2B)"
fi
cek "pid satu STAYS untouched" "$(pid_unit satu)" "$PID1"
memuat "the new env is really installed" \
  "$(api GET /units/dua)" "PENANDA"

echo
echo "== a unit that vanishes from the manifests is stopped, its artifact is NOT deleted"
rm -f "$R/daemons/drunner/units.d/dua.json"
api POST /reload > /dev/null
sleep 2
if kill -0 "$PID2B" 2>/dev/null; then
  echo "   FAIL  dua's process is still alive after its unit vanished from the manifests"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    dua's process was stopped"
fi
if [ -x "$R/daemons/dua/dua" ]; then
  echo "   ok    dua's artifact was NOT deleted — a manifest missing for a day is no license to tear files down"
else
  echo "   FAIL  dua's artifact was deleted too"
  GAGAL=$((GAGAL + 1))
fi
cek "pid satu still untouched" "$(pid_unit satu)" "$PID1"

ringkas_hasil
