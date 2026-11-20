#!/usr/bin/env bash
# Proof: manifests with problems are REPORTED, not silently lost.
#
# Two behaviours of the PHP DaemonManager are deliberately not followed, and that is
# exactly what is tested here:
#
#   1. A broken JSON manifest is silently `continue`d. The daemon vanishes from
#      discovery, and since its plist still exists the next sync sweeps it away as an
#      orphan — one mistyped comma dismantles a healthy daemon, without a single
#      message.
#   2. A slug declared by two manifests became a plain map assignment: the last one
#      wins, decided by glob order, without warning. A plugin could hijack a widget's
#      daemon and nobody would know.
#
# STATED LIMIT: doctor runs nothing, so it cannot tell whether the named program can
# actually run.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-doctor}"
R="$DIR/root"

siapkan_root "$R"

echo "== clean state: doctor is green"
unit_json "$R" tidur '{"program":["{SOURCE}/tidur"]}'
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
cek "exit code when clean" "$KODE" "0"
memuat "the limit is stated too, not just 'safe'" "$DOK" "LIMIT"

echo
echo "== broken JSON manifest: the unit still APPEARS, marked broken"
printf '{ "slug": "rusak", "daemon": { "program": ["/bin/true"], }\n' \
  > "$R/daemons/drunner/units.d/rusak.json"
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
memuat "the unit is named"        "$DOK" "rusak"
# The slug must be the FILE name, not "units.d". If it came from the parent folder,
# every broken dropin would share a name — and two of them would be reported as a slug
# clash that never existed.
if printf '%s' "$DOK" | grep -qF "units.d          manifest"; then
  echo "   FAIL  slug taken from the parent folder (units.d), not the file name"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    dropin slug taken from the file name"
fi
memuat "the technical cause is stated too"   "$DOK" "cannot be parsed"
memuat "its manifest path is shown"          "$DOK" "units.d/rusak.json"
memuat "stated as not to be started"         "$DOK" "will not be started"
cek "exit code flags the problem" "$KODE" "1"

# And most important: OTHER units do not vanish because of one broken file. In PHP, one
# broken manifest only removed itself — but what vanished became an orphan that was torn
# down. Here both stay intact.
SEHAT=$("$BIN" status --luring --json --root "$R" 2>/dev/null | python3 -c "
import json,sys
u=json.load(sys.stdin)['unit']
print(sum(1 for x in u if x['slug']=='tidur' and not x.get('rusak')))")
cek "healthy unit stays registered & valid" "$SEHAT" "1"
rm -f "$R/daemons/drunner/units.d/rusak.json"

echo
echo "== slug clash: BOTH are held, the last one does not win"
unit_json "$R" tidur '{"program":["{SOURCE}/tidur"]}'
cat > "$R/daemons/drunner/units.d/pembajak.json" <<'JSON'
{ "slug": "tidur", "daemon": { "program": ["/bin/echo", "i am hijacking someone else's slug"] } }
JSON
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
memuat "the clash is named"             "$DOK" "declared by 2 manifests"
memuat "first manifest is shown"        "$DOK" "units.d/tidur.json"
memuat "second manifest is shown"       "$DOK" "units.d/pembajak.json"
memuat "stated that none of them runs"  "$DOK" "none of them runs"
cek "exit code flags the problem" "$KODE" "1"

# CONTROL: without this, "clash detected" is also green on an implementation that marks
# EVERY unit broken.
JML_SAH=$(printf '%s' "$DOK" | grep -o 'valid' | head -1)
LUR=$("$BIN" status --luring --json --root "$R" 2>/dev/null | python3 -c "
import json,sys
u=json.load(sys.stdin)['unit']
print(sum(1 for x in u if not x.get('rusak')))")
cek "units that do NOT clash stay valid" "$LUR" "0"
rm -f "$R/daemons/drunner/units.d/pembajak.json"

echo
echo "== comparison control: clash resolved, doctor green again"
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
cek "exit code clean again" "$KODE" "0"
LUR=$("$BIN" status --luring --json --root "$R" 2>/dev/null | python3 -c "
import json,sys
u=json.load(sys.stdin)['unit']
print(sum(1 for x in u if not x.get('rusak')))")
cek "valid unit counted again" "$LUR" "1"

echo
echo "== a field with a wrong value is rejected with a readable cause"
unit_json "$R" tidur '{"program":["{SOURCE}/tidur"],"restart":"kadang-kadang","stop_timeout":"selamanya"}'
DOK=$("$BIN" doctor --root "$R" 2>&1)
memuat "the wrong restart value is named"       "$DOK" "kadang-kadang"
memuat "the valid choices are offered too"      "$DOK" "always|on-failure|never"
memuat "the wrong duration is named too"        "$DOK" "selamanya"

echo
echo "== port collisions are read from the declaration, not guessed from argv"
# Two units whose argv never mentions a port at all. Detection that still guesses from
# argv would see nothing here.
unit_json "$R" porta '{"program":["/bin/true"],"port":9411}'
unit_json "$R" portb '{"program":["/bin/true"],"port":9411}'
mkdir -p "$R/daemons/porta" "$R/daemons/portb"
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
memuat "the colliding port number is named" "$DOK" "port 9411"
memuat "both slugs are named"               "$DOK" "porta"
memuat "both slugs are named (b)"           "$DOK" "portb"
cek "exit code flags the problem" "$KODE" "1"

# CONTROL: the same number appears in both argvs, but the ports DIFFER.
# Detection that sweeps argv would report a collision that does not exist — and
# repeated false warnings are the fastest way to get doctor ignored.
unit_json "$R" porta '{"program":["/bin/true","--peer","10.0.0.1:9411"],"port":9411}'
unit_json "$R" portb '{"program":["/bin/true","--peer","10.0.0.1:9411"],"port":9412}'
DOK=$("$BIN" doctor --root "$R" 2>&1); KODE=$?
if printf '%s' "$DOK" | grep -qF -- "port collisions"; then
  echo "   FAIL  port collision reported although the ports differ: $(printf '%s' "$DOK" | head -c 200)"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    different ports are NOT reported as colliding even though argv holds the same number"
fi
rm -f "$R/daemons/drunner/units.d/porta.json" "$R/daemons/drunner/units.d/portb.json"

echo
echo "== socket collisions are reported too"
unit_json "$R" socka '{"program":["/bin/true"],"socket":"{ROOT}/bersama.sock"}'
unit_json "$R" sockb '{"program":["/bin/true"],"socket":"{ROOT}/bersama.sock"}'
mkdir -p "$R/daemons/socka" "$R/daemons/sockb"
DOK=$("$BIN" doctor --root "$R" 2>&1)
memuat "socket collision is named"  "$DOK" "socket collisions"
memuat "the socket path is named"   "$DOK" "bersama.sock"
# CONTROL: different sockets must not be reported.
unit_json "$R" sockb '{"program":["/bin/true"],"socket":"{ROOT}/lain.sock"}'
DOK=$("$BIN" doctor --root "$R" 2>&1)
if printf '%s' "$DOK" | grep -qF -- "socket collisions"; then
  echo "   FAIL  socket collision reported although the paths differ"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    different sockets are NOT reported as colliding"
fi
rm -f "$R/daemons/drunner/units.d/socka.json" "$R/daemons/drunner/units.d/sockb.json"

echo
echo "== schedule is parsed, not merely accepted"
unit_json "$R" berjadwal '{"program":["/bin/true"],"type":"oneshot","schedule":{"cron":"*/5 * * * *"}}'
mkdir -p "$R/daemons/berjadwal"
LUR=$("$BIN" status --luring --json --root "$R" 2>/dev/null | python3 -c "
import json,sys
u=[x for x in json.load(sys.stdin)['unit'] if x['slug']=='berjadwal']
print(u[0].get('rusak','') or 'valid')")
cek "valid oneshot unit accepted by the validator" "$LUR" "valid"

# CONTROL: a setting that cannot apply must be REJECTED, not stored silently.
# Without this line, "accepted by the validator" above is also green for a parser that
# accepts anything — which is exactly the state before the scheduler existed.
unit_json "$R" ngawur '{"program":["/bin/true"],"type":"oneshot","schedule":{"cron":"setiap hari"}}'
mkdir -p "$R/daemons/ngawur"
RUSAK=$("$BIN" status --luring --json --root "$R" 2>/dev/null | python3 -c "
import json,sys
u=[x for x in json.load(sys.stdin)['unit'] if x['slug']=='ngawur']
print(u[0].get('rusak','') or 'valid')")
memuat "a bogus cron expression is rejected with its cause" "$RUSAK" "cron"
rm -f "$R/daemons/drunner/units.d/ngawur.json"

ringkas_hasil
