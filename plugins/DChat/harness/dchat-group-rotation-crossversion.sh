#!/bin/bash
# Cross-version kernel compat for group key rotation: two plain p2pd from different binaries
# talk on the kemenpora-dev VPS.
#   NEW (p2pd:lv)  = HEAD, `topic_keys` = LIST of keys per topic (cap 64)
#   OLD (p2pd:old) = 315b811, `topic_keys` = ONE key per topic
# Hypothesis under test: an old peer keeps talking with the last key it got but loses pre-rotation history.
#
# Prerequisites (once):
#   docker --context kemenpora-dev build -t p2pd:lv  -f daemons/p2p/Dockerfile daemons/p2p
#   git archive 315b811 daemons/p2p | tar -x -C /tmp/old-src
#   docker --context kemenpora-dev build -t p2pd:old -f /tmp/old-src/daemons/p2p/Dockerfile /tmp/old-src/daemons/p2p
set -uo pipefail

DK="docker --context kemenpora-dev"; HOST=root@72.62.122.22
NEW=http://127.0.0.1:13151   # p2pd:lv
OLD=http://127.0.0.1:13152   # p2pd:old
LULUS=0; GAGAL=0
ok()  { echo "  ✓ $1"; LULUS=$((LULUS+1)); }
bad() { echo "  ✗ $1"; GAGAL=$((GAGAL+1)); }

PYQ=$(mktemp); cat > "$PYQ" <<'PY'
import sys, json
try:
    d = json.load(sys.stdin)
except Exception:
    print(""); sys.exit(0)
print(eval(sys.argv[1]))
PY
q() { python3 "$PYQ" "$1"; }
rnd() { python3 -c 'import secrets;print(secrets.token_hex(32))'; }
# A missing key must count as unreadable; the kernel marker starts with byte \x01.
baca() { curl -s "$1/docs/entries?topic=$TOPIC" | q "int('$2' in d['entries'] and not d['entries']['$2'].startswith('\x01dlenc1:'))"; }
ada()  { curl -s "$1/docs/entries?topic=$TOPIC" | q "int('$2' in d['entries'])"; }

cleanup() { pkill -f "13151:127.0.0.1:13151" 2>/dev/null; rm -f "$PYQ"; }
trap cleanup EXIT

echo "== Two peers on different kernel versions on the kemenpora-dev VPS =="
$DK network create lvxv >/dev/null 2>&1
$DK rm -f xvpeer-new xvpeer-old >/dev/null 2>&1
$DK run -d --name xvpeer-new --network lvxv -p 127.0.0.1:13151:3040 -e RUST_LOG=info \
  p2pd:lv --addr 0.0.0.0:3040 --identity /data/identity.key --allow-origin http://localhost:5758 >/dev/null
$DK run -d --name xvpeer-old --network lvxv -p 127.0.0.1:13152:3040 -e RUST_LOG=info \
  p2pd:old --addr 0.0.0.0:3040 --identity /data/identity.key --allow-origin http://localhost:5758 >/dev/null
pkill -f "13151:127.0.0.1:13151" 2>/dev/null; sleep 1
ssh -f -N -o ExitOnForwardFailure=yes -L 13151:127.0.0.1:13151 -L 13152:127.0.0.1:13152 $HOST || exit 1
sleep 10

NID=$(curl -s $NEW/identity | q 'd["endpoint_id"]')
OID=$(curl -s $OLD/identity | q 'd["endpoint_id"]')
[ -n "$NID" ] && [ -n "$OID" ] || { echo "daemon not responding"; exit 1; }
echo "  NEW=${NID:0:12}…  OLD=${OID:0:12}…"

TOPIC=$(rnd); K0=$(rnd); K1=$(rnd)
curl -s -XPOST $NEW/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$OID\"]}" >/dev/null
curl -s -XPOST $OLD/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$NID\"]}" >/dev/null
sleep 12

key() { curl -s -XPOST "$1/docs/key" -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"key_hex\":\"$2\"}" >/dev/null; }
tulis() { curl -s -XPOST "$1/docs/put" -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"key\":\"$2\",\"value\":\"$3\"}" >/dev/null; }

echo
echo "== Before rotation: one key, two versions =="
key $NEW $K0; key $OLD $K0
tulis $NEW m0 "from-new-before-rotation"; sleep 6
tulis $OLD m1 "from-old-before-rotation"; sleep 8
[ "$(ada $OLD m0)" = "1" ] && ok "doc crosses NEW→OLD (no wire incompatibility)" || bad "m0 did not reach the old peer"
[ "$(ada $NEW m1)" = "1" ] && ok "doc crosses OLD→NEW" || bad "m1 did not reach the new peer"
[ "$(baca $OLD m0)" = "1" ] && ok "OLD peer decrypts NEW peer write" || bad "old peer failed to decrypt m0"
[ "$(baca $NEW m1)" = "1" ] && ok "NEW peer decrypts OLD peer write" || bad "new peer failed to decrypt m1"

echo
echo "== Rotation: both sides register the full history, oldest → newest (like FE registerKey) =="
key $NEW $K0; key $NEW $K1
key $OLD $K0; key $OLD $K1     # old kernel keeps only the LAST key (K1)
tulis $NEW m2 "from-new-after-rotation"; sleep 6
tulis $OLD m3 "from-old-after-rotation"; sleep 8

[ "$(baca $OLD m2)" = "1" ] && ok "OLD peer still talks after rotation (reads new-key message)" \
  || bad "old peer cannot read post-rotation message — rotation BREAKS the old peer"
[ "$(baca $NEW m3)" = "1" ] && ok "OLD peer post-rotation write readable by NEW peer" \
  || bad "new peer cannot read m3 — old peer encrypted with the wrong key"
[ "$(baca $NEW m0)" = "1" ] && [ "$(baca $NEW m1)" = "1" ] \
  && ok "NEW peer still reads ALL pre-rotation history" || bad "new peer lost history"

# Pins the old version cost: one key per topic locks pre-rotation history on its side (why HEAD made `topic_keys` a list).
[ "$(baca $OLD m0)" = "0" ] && [ "$(baca $OLD m1)" = "0" ] \
  && ok "old-version cost confirmed: pre-rotation history locked on its side" \
  || bad "old peer STILL reads history — the 'one key' assumption is wrong, recheck"

echo
echo "== $LULUS passed, $GAGAL failed =="
$DK rm -f xvpeer-new xvpeer-old >/dev/null 2>&1
[ "$GAGAL" -eq 0 ]
