#!/usr/bin/env bash
# Proof: a discovered unit RUNS by itself — with no manual step at all — unless another
# party is still entitled to run it.
#
# This is the contract this package promises: a package carries its own setup in its
# manifest, and the runner that reads it runs it. Demanding `ambil-alih` after every
# install means a daemon that does not start without anyone knowing why — and that is the
# costliest failure class here, because no error ever comes out of it.
#
# What makes this proof non-trivial: the default rule "run" MUST still lose to two
# things, and the two must not be conflated with each other —
#
#   1. a launchd plist that still exists  → launchd will run it itself at the next
#      login; two processes fighting over one port raise no error at all
#   2. a unit the operator deliberately RELEASED → that intent must persist; if "not yet
#      decided" and "decided no" are stored as the same value, `kembalikan` only lasts
#      until the next reload
#
# The plist dir used here is FAKE (--launch-agents-dir). Testing this rule against the
# real ~/Library/LaunchAgents would mean fabricating files next to the plists of daemons
# that are genuinely live on this machine.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-otomatis}"
R="$DIR/root"; RT="$DIR/rt"; LA="$DIR/launchagents"

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"
siapkan_rt "$RT"
rm -rf "$LA"; mkdir -p "$LA"

blok_tidur() {
  cat <<JSON
{
  "program":["{SOURCE}/$1"],
  "restart":"always",
  "backoff":{"min":"200ms","max":"400ms","factor":1}
}
JSON
}

# Three identical units. The only difference between them is the state OUTSIDE the
# manifest — and that is what lets this script separate the causes.
for u in otomatis berplist dilepas; do
  mkdir -p "$R/daemons/$u"
  cp "$R/daemons/tidur/tidur" "$R/daemons/$u/$u"
  chmod +x "$R/daemons/$u/$u"
  unit_json "$R" "$u" "$(blok_tidur "$u")"
done

# CONTROL 1: the launchd plist for this slug still exists.
cat > "$LA/com.dlabs.server-test.daemon.berplist.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>Label</key>
<string>com.dlabs.server-test.daemon.berplist</string></dict></plist>
PLIST

nyalakan_runner "$R" "$RT" --launch-agents-dir "$LA" || exit 1

echo "== a discovered unit runs by itself, without ambil-alih"
tunggu_status otomatis running 15 || { echo "   FAIL  otomatis never ran"; GAGAL=$((GAGAL+1)); }
cek "otomatis started without a single command" "$(status_unit otomatis)" "running"
lebih_dari "otomatis has a pid" "$(pid_unit otomatis)" 0

echo
echo "== CONTROL 1: a unit still held by launchd is NOT started"
cek "berplist is held" "$(status_unit berplist)" "observed"
cek "berplist has no pid" "$(pid_unit berplist)" "0"
SEBAB=$(api GET "/units/berplist" | python3 -c "import json,sys;print(json.load(sys.stdin).get('sebab',''))")
# The cause must mention launchd. "observed" with no reason sends people to inspect the
# manifest for a problem that lives in ~/Library/LaunchAgents.
memuat "the cause mentions launchd" "$SEBAB" "launchd"
memuat "the cause mentions the way out" "$SEBAB" "ambil-alih berplist"

echo
echo "== stopping a unit is NOT releasing it from the runner"
# Two unit_state rows that look the same (dikelola = 0) must behave differently, and
# that is the only reason the kelola_diputuskan column exists. `stop` writes a row to
# keep the disabled marker, and that row must not read as a statement that the runner is
# no longer in charge — if it did, `start` after `stop` would answer ok and then run
# nothing, and the cause shown would send the operator to a launchd that has nothing to
# do with what they just did.
api POST "/units/otomatis/stop" > /dev/null 2>&1
sleep 1
cek "otomatis stopped after stop" "$(status_unit otomatis)" "disabled"
api POST "/units/otomatis/start" > /dev/null 2>&1
tunggu_status otomatis running 15 || { echo "   FAIL  otomatis could not be revived after stop"; GAGAL=$((GAGAL+1)); }
cek "start after stop revives it" "$(status_unit otomatis)" "running"
cek "and with no cause holding it back" \
  "$(api GET "/units/otomatis" | python3 -c "import json,sys;print(json.load(sys.stdin).get('sebab',''))")" ""

echo
echo "== CONTROL 2: a deliberately RELEASED unit stays released, even without a plist"
tunggu_status dilepas running 15 || { echo "   FAIL  dilepas never ran beforehand"; GAGAL=$((GAGAL+1)); }
"$BIN" kembalikan --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" dilepas > /dev/null 2>&1
sleep 1
# "disabled", not "observed": `kembalikan` stops it first, and a manual stop is marked
# that way.
cek "dilepas stopped after kembalikan" "$(status_unit dilepas)" "disabled"
cek "dilepas pid is empty" "$(pid_unit dilepas)" "0"

# WHICH DOOR REALLY HOLDS IT? There are two, and conflating them is the mistake
# recorded in CLAUDE.md §2b: `stop` writes a persistent "disabled" marker, AND a
# "released" record is written separately. If all that is checked is "still stopped
# after reload", what is proven is the disabled marker — the released record might
# never have been read by anyone.
#
# `start` removes the FIRST DOOR (SetDimatikan false) and then tries to run it. All
# that remains to hold it is the released record. This is no invented scenario:
# `kembalikan` is followed by `daemon:sync` which rewrites the plist, and between the
# two there is a window when this unit has no plist at all — exactly the state that
# makes the automatic rule start it.
api POST "/units/dilepas/start" > /dev/null 2>&1
sleep 2
cek "start does NOT revive the released unit" "$(status_unit dilepas)" "observed"
cek "dilepas pid stays empty" "$(pid_unit dilepas)" "0"
SEBAB_L=$(api GET "/units/dilepas" | python3 -c "import json,sys;print(json.load(sys.stdin).get('sebab',''))")
memuat "the cause says it was released" "$SEBAB_L" "released from the runner"

# And that intent must survive a reload. If "not yet decided" and "decided no" are
# stored as the same value, the automatic rule starts it again here with nobody asking.
api POST "/reload" > /dev/null 2>&1
sleep 2
cek "dilepas STAYS released after reload" "$(status_unit dilepas)" "observed"
cek "otomatis unaffected by reload" "$(status_unit otomatis)" "running"

ringkas_hasil
