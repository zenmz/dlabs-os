#!/bin/bash
# DChat group key rotation regression: three plain p2pd (kernel only, no Laravel/browser).
# Checks that history stays readable after consecutive rotations past the old cap (8), and that
# a removed member loses later messages while old ones stay readable. Mirrors the frontend:
#   - group key = random 32 bytes per epoch (`lib/groups.js::genGroupKey`)
#   - the whole key history is re-registered oldest → newest (`stores/conversations.svelte.js::registerKey`)
#   - the removed member never receives later epoch keys
#
# Usage:
#   bash plugins/DChat/harness/dchat-group-rotation-e2e.sh --local=/path/to/p2pd   # three local daemons
#   bash plugins/DChat/harness/dchat-group-rotation-e2e.sh                         # three VPS containers
#
# VPS mode prerequisite (once):
#   docker --context kemenpora-dev build -t p2pd:lv -f daemons/p2p/Dockerfile daemons/p2p
#
# --allow-origin must not be '*': tower-http panics at boot.
set -uo pipefail

MODE_LOCAL=""
case "${1:-}" in --local=*) MODE_LOCAL="${1#--local=}";; esac

LULUS=0; GAGAL=0
ok()  { echo "  ✓ $1"; LULUS=$((LULUS+1)); }
bad() { echo "  ✗ $1"; GAGAL=$((GAGAL+1)); }

# JSON helper lives in a separate file: python3 -c with f-strings inside bash strings fails silently.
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

# Count of messages still readable (no `\x01dlenc1:` marker) on one node.
PYC=$(mktemp); cat > "$PYC" <<'PY'
import sys, json
d = json.load(sys.stdin)["entries"]
prefix = sys.argv[1]
readable = [k for k, v in d.items() if k.startswith(prefix) and not v.startswith("\x01dlenc1:")]
print(len(readable))
PY
terbaca() { curl -s "$1/docs/entries?topic=$TOPIC" | python3 "$PYC" "${2:-m}"; }
punya()  { curl -s "$1/docs/entries?topic=$TOPIC" | q "sum(1 for k in d['entries'] if k.startswith('${2:-m}'))"; }
# A missing key must count as unreadable: `entries.get(k,'')` would pass the empty string as plaintext.
satu() { curl -s "$1/docs/entries?topic=$TOPIC" | q "int('$2' in d['entries'] and not d['entries']['$2'].startswith('\x01dlenc1:'))"; }

A=http://127.0.0.1:13141; B=http://127.0.0.1:13142; C=http://127.0.0.1:13143
PIDS=(); SP=""
cleanup() {
  for p in "${PIDS[@]:-}"; do kill "$p" 2>/dev/null; done
  [ -n "$MODE_LOCAL" ] || pkill -f "13141:127.0.0.1:13141" 2>/dev/null
  rm -f "$PYQ" "$PYC"
}
trap cleanup EXIT

if [ -n "$MODE_LOCAL" ]; then
  echo "== Three local daemons from $MODE_LOCAL =="
  [ -x "$MODE_LOCAL" ] || { echo "binary missing or not executable"; exit 1; }
  RUNTIME=$(mktemp -d)
  i=0
  for port in 13141 13142 13143; do
    i=$((i+1)); mkdir -p "$RUNTIME/n$i"
    # Runtime dir = parent of --identity: does not touch production storage.
    "$MODE_LOCAL" --addr 127.0.0.1:$port --identity "$RUNTIME/n$i/identity.key" \
      --config "$RUNTIME/n$i/config.json" > "$RUNTIME/n$i/log.txt" 2>&1 &
    PIDS+=($!)
  done
  sleep 8
else
  echo "== Three plain p2pd containers on the kemenpora-dev VPS =="
  DK="docker --context kemenpora-dev"; HOST=root@72.62.122.22
  $DK network create lvrot >/dev/null 2>&1
  $DK rm -f rotpeer-a rotpeer-b rotpeer-c >/dev/null 2>&1
  for n in rotpeer-a:13141 rotpeer-b:13142 rotpeer-c:13143; do
    c="${n%%:*}"; p="${n##*:}"
    $DK run -d --name "$c" --network lvrot -p 127.0.0.1:$p:3040 -e RUST_LOG=info \
      p2pd:lv --addr 0.0.0.0:3040 --identity /data/identity.key \
      --allow-origin http://localhost:5758 >/dev/null
  done
  pkill -f "13141:127.0.0.1:13141" 2>/dev/null; sleep 1
  ssh -f -N -o ExitOnForwardFailure=yes -L 13141:127.0.0.1:13141 -L 13142:127.0.0.1:13142 \
    -L 13143:127.0.0.1:13143 $HOST || exit 1
  sleep 10
fi

AID=$(curl -s $A/identity | q 'd["endpoint_id"]')
BID=$(curl -s $B/identity | q 'd["endpoint_id"]')
CID=$(curl -s $C/identity | q 'd["endpoint_id"]')
[ -n "$AID" ] && [ -n "$BID" ] && [ -n "$CID" ] || { echo "daemon not responding"; exit 1; }
echo "  A=${AID:0:12}…  B=${BID:0:12}…  C=${CID:0:12}…"

TOPIC=$(rnd)
# Three explicit calls: a "url:id:id" list split on `:` breaks because the URL itself contains colons.
join() { curl -s -XPOST "$1/docs" -H 'content-type: application/json' \
  -d "{\"topic\":\"$TOPIC\",\"members\":[\"$2\",\"$3\"]}"; }
[ "$(join $A "$BID" "$CID" | q "d.get('ok')")" = "True" ] || { echo "join A failed"; exit 1; }
[ "$(join $B "$AID" "$CID" | q "d.get('ok')")" = "True" ] || { echo "join B failed"; exit 1; }
[ "$(join $C "$AID" "$BID" | q "d.get('ok')")" = "True" ] || { echo "join C failed"; exit 1; }
sleep 12

# Register the whole key history, oldest → newest, like frontend registerKey.
KEYS=()
daftar() { local node=$1 i; for (( i=${#KEYS[@]}-1; i>=0; i-- )); do
  curl -s -XPOST $node/docs/key -H 'content-type: application/json' \
    -d "{\"topic\":\"$TOPIC\",\"key_hex\":\"${KEYS[$i]}\"}" >/dev/null; done; }
tulis() { curl -s -XPOST $A/docs/put -H 'content-type: application/json' \
  -d "{\"topic\":\"$TOPIC\",\"key\":\"m$1\",\"value\":\"message-epoch-$1\"}" >/dev/null; }

echo
echo "== Epoch 0: all three in one group =="
KEYS=("$(rnd)"); daftar $A; daftar $B; daftar $C
tulis 0; sleep 6
# Gate: if the doc never reaches the other peers, every later assertion is meaningless; on one macOS host local gossip often fails to connect, use VPS mode.
if [ "$(punya $B)" = "0" ] || [ "$(punya $C)" = "0" ]; then
  bad "doc did not reach B/C — environment cannot test the receiving side (B=$(punya $B) C=$(punya $C))"
  echo "  (remaining cross-peer assertions SKIPPED; below only tests the writer node)"
  LINTAS_PEER=0
else
  LINTAS_PEER=1
fi
[ "$(satu $C m0)" = "1" ] && ok "C reads the epoch 0 message" || bad "C cannot read the epoch 0 message"

echo
echo "== C removed, then 10 consecutive rotations (past the OLD cap of 8) =="
for e in $(seq 1 10); do
  KEYS=("$(rnd)" "${KEYS[@]}")   # newest first (FE storage shape)
  daftar $A; daftar $B           # C deliberately gets no new key
  tulis $e; sleep 1
done
sleep 8

TA=$(terbaca $A); TB=$(terbaca $B); TC=$(terbaca $C)
[ "$TA" = "11" ] && ok "A reads ALL 11 messages (history survives past the 8th rotation)" \
  || bad "A reads only $TA of 11 — history dies at the key cap"
if [ "$LINTAS_PEER" = "1" ]; then
  [ "$TB" = "11" ] && ok "B (remaining member) also reads 11 messages" \
    || bad "B reads only $TB of 11"
  [ "$TC" = "1" ] && ok "removed C still reads only its old message (1)" \
    || bad "C reads $TC messages — should be epoch 0 only"
else
  echo "  – B/C assertions skipped (doc did not arrive; B=$TB C=$TC, these numbers are not results)"
fi

echo
echo "== Continue to 70 rotations: the cap of 64 cuts the OLDEST, not random =="
for e in $(seq 11 70); do
  KEYS=("$(rnd)" "${KEYS[@]}")
  daftar $A; daftar $B
  tulis $e
done
sleep 8

TA=$(terbaca $A)
# 71 keys registered, kernel keeps the newest 64, so the 7 oldest messages stay locked; pinned so a silent change of the cap fails here.
[ "$TA" = "64" ] && ok "A reads the 64 newest messages; 7 oldest locked per the cap" \
  || bad "A reads $TA messages — kernel/frontend cap no longer 64?"
[ "$(satu $A m70)" = "1" ] && ok "newest message still readable (top key not dropped)" \
  || bad "newest message NOT readable — the wrong end was cut"

echo
echo "== $LULUS passed, $GAGAL failed =="
[ "$GAGAL" -eq 0 ]
