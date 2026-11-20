#!/bin/bash
# DChat lifecycle regression: categories B/C/D/E/G/H in plugins/DChat/docs/dchat-test-scenarios.yml.
# Sibling of dchat-transport-e2e.sh: that one asks "do the bytes cross", this one asks "does the
# conversation SURVIVE" when something dies, drops, restarts or sends twice over two paths.
#
# NOT tested here:
#   - The DChat UI (no Svelte, no browser). If a section is green but users still see doubled
#     messages, the defect is in fold/render.
#   - DISPLAY order. The kernel has no opinion: `msg:{author}:{ts}` is an opaque key and ts comes
#     from the WRITER clock; only "ts arrives as-is" is provable here (ordering is `crdtHistory()`
#     in resources/js/plugins/dchat/service.js, guarded by `npm run test:js`, see section `skew`).
#   - Encryption: values are written plain so assertions can read them (groupkeys.test.js +
#     dchat-group-rotation-*.sh guard that path).
#
# Usage:
#   bash plugins/DChat/harness/dchat-lifecycle-e2e.sh                 # all sections (~25 minutes)
#   bash plugins/DChat/harness/dchat-lifecycle-e2e.sh --only=urutan
#     sections: urutan | serempak | keduanya-mati | boot-tertunda | tutup-cepat
#             | flap | pulih | skew | dual-carry | dedupe | reaksi-cabut
#             | putmany | lupakan-topic
#
# PROVING THE TESTS TEST SOMETHING (required): each section has a sabotage that breaks exactly
# the mechanism under test and must go RED:
#     PALSU=urutan        bash ... --only=urutan        (10 messages not sent)
#     PALSU=serempak      bash ... --only=serempak      (B does not write)
#     PALSU=keduanya-mati bash ... --only=keduanya-mati (docs deleted while down)
#     PALSU=boot-tertunda bash ... --only=boot-tertunda (deposit not sent)
#     PALSU=tutup-cepat   bash ... --only=tutup-cepat   (outbox deleted while down)
#   `tutup-cepat` has a better red proof than sabotage, because the defect was REAL: run with the
#   image from before the outbox durability fix:
#     IMG=p2pd:outbox-lama bash ... --only=tutup-cepat  → RED (deposit lost permanently)
#     IMG=p2pd:lv          bash ... --only=tutup-cepat  → GREEN
#     PALSU=flap          bash ... --only=flap          (never reconnected)
#     PALSU=pulih         bash ... --only=pulih         (same)
#     PALSU=skew          bash ... --only=skew          (ts distorted on write)
#     PALSU=dual-carry    bash ... --only=dual-carry    (second-path ts shifted, idempotency breaks → 2 keys)
#     PALSU=dedupe        bash ... --only=dedupe        (id differs per send)
#     PALSU=reaksi-cabut  bash ... --only=reaksi-cabut  (revoke not sent)
#     PALSU=putmany       bash ... --only=putmany       (entries emptied)
#     PALSU=lupakan-topic bash ... --only=lupakan-topic (forget not called)
#   There is deliberately NO section for the `forget` x `join` race: it was tried and removed because
#   it cannot discriminate (it passed 2/2 on the kernel before the fix and failed 1/2 after). The
#   defect needs `forget` to land in the narrow window between gate removal and the `topics`
#   insert in `ensure_subscribed`; landing after the insert is far likelier and then BOTH old and
#   new kernels miss messages until the 5-minute resubscribe tick, which looks identical from
#   outside. Telling them apart needs a test hook inside the kernel, not an HTTP request.
#   The last two sections test endpoints that are NEW, so their best red proof is a kernel without
#   the endpoint (both answer 404):
#     IMG=p2pd:lama bash ... --only=putmany        → RED
#     IMG=p2pd:lama bash ... --only=lupakan-topic  → RED
#   The sabotage is always printed at the head of the section so red output is never read as a product regression.
#
# Prerequisites (once):
#   docker --context kemenpora-dev build -t p2pd:lv -f daemons/p2p/Dockerfile daemons/p2p
# The script starts/stops its own containers and opens its own SSH tunnel. Ports and container
# names differ from dchat-transport-e2e.sh (13151+ vs 13141+, lcpeer-* vs lvpeer-*) so both can run together.
#
# --allow-origin must not be '*': tower-http panics at boot and the daemon dies before serving.
set -uo pipefail

DK="docker --context kemenpora-dev"
HOST=root@72.62.122.22
IMG="${IMG:-p2pd:lv}"
NET=lcdiag
CA=lcpeer-a; CB=lcpeer-b
A=http://127.0.0.1:13151
B=http://127.0.0.1:13152
ONLY="${1:---only=semua}"; ONLY="${ONLY#--only=}"
PALSU="${PALSU:-}"
LULUS=0; GAGAL=0

ok()  { echo "  ✓ $1"; LULUS=$((LULUS+1)); }
bad() { echo "  ✗ $1"; GAGAL=$((GAGAL+1)); }
run() { case "$ONLY" in semua|"$1") return 0;; *) return 1;; esac; }
# Is sabotage active for this section? Used as `sabot && <broken step>`.
sabot() { [ "$PALSU" = "$1" ]; }
lapor_sabot() { sabot "$1" && echo "  ⚠ SABOTAGE ACTIVE (PALSU=$1) — this section MUST go red"; return 0; }

# JSON helper as a separate .py file, not `python3 -c` with f-strings inside bash strings: escaped quotes fail silently and assertions report FAILED for a correct product.
PYQ=$(mktemp); cat > "$PYQ" <<'PY'
import sys, json
expr = sys.argv[1]
try:
    d = json.load(sys.stdin)
except Exception:
    print(""); sys.exit(0)
print(eval(expr))
PY
q() { python3 "$PYQ" "$1"; }

cleanup() { rm -f "$PYQ" "$PYPUT" /tmp/dlc_*; }
trap cleanup EXIT

# `value` in /docs/put is a STRING, not an object: `"value":{...}` gets a 400 that curl output to /dev/null would swallow silently, so the body is built by python.
PYPUT=$(mktemp); cat > "$PYPUT" <<'PYP'
import sys, json
topic, key, value = sys.argv[1], sys.argv[2], sys.argv[3]
sys.stdout.write(json.dumps({"topic": topic, "key": key, "value": value}))
PYP
put() {  # $1=url $2=topic $3=key $4=value (plain text; JSON-encoded here)
  local r
  # The body file must be unique per caller (`serempak` runs two parallel writers); $BASHPID does not exist in bash 3.2 (macOS), mktemp works on both.
  local bd; bd=$(mktemp "/tmp/dlc_put.XXXXXX")
  python3 "$PYPUT" "$2" "$3" "$4" > "$bd"
  r=$(curl -s -XPOST "$1/docs/put" -H 'content-type: application/json' --data-binary @"$bd"); rm -f "$bd"
  case "$r" in *'"ok":true'*) return 0;; *) echo "  ! put failed: $r" >&2; return 1;; esac
}
kunci_n() {  # $1=url $2=topic $3=prefix → number of keys with that prefix
  curl -s "$1/docs/entries?topic=$2" | q 'sum(1 for k in d.get("entries",{}) if k.startswith("'$3'"))'
}
kunci_set() {  # $1=url $2=topic $3=prefix → sorted key list, one per line
  curl -s "$1/docs/entries?topic=$2" | q '"\n".join(sorted(k for k in d.get("entries",{}) if k.startswith("'$3'")))'
}
sehat() { [ "$(curl -s --max-time 10 "$1/healthz")" = "ok" ]; }
tunggu_sehat() { local i; for i in $(seq 1 "${2:-60}"); do sehat "$1" && return 0; sleep 1; done; return 1; }
# Re-check identity after every stop/start: if endpoint_id changed, the live container is not the one tested.
sama_id() { [ "$(curl -s "$1/identity" | q 'd["endpoint_id"]')" = "$2" ]; }

echo "== Prepare 2 peers on the VPS (image $IMG) =="
$DK network create $NET >/dev/null 2>&1
$DK rm -f $CA $CB >/dev/null 2>&1
i=0
for c in $CA $CB; do
  $DK run -d --name "$c" --network $NET -p 127.0.0.1:$((13151 + i)):3040 \
    -e RUST_LOG="${RUST_LOG_P2PD:-info}" \
    -e P2P_LIVENESS_TTL_MS=60000 -e P2P_LIVENESS_GRACE_MS=30000 -e P2P_LIVENESS_FAIL_STREAK=2 \
    "$IMG" --addr 0.0.0.0:3040 --identity /data/identity.key \
    --allow-origin http://localhost:5758 >/dev/null
  i=$((i + 1))
done
# The old tunnel must die first, otherwise ssh fails to bind.
pkill -f "13151:127.0.0.1:13151" 2>/dev/null; sleep 1
ssh -f -N -o ExitOnForwardFailure=yes -L 13151:127.0.0.1:13151 -L 13152:127.0.0.1:13152 $HOST || exit 1
sleep 8

AID=$(curl -s $A/identity | q 'd["endpoint_id"]')
BID=$(curl -s $B/identity | q 'd["endpoint_id"]')
[ -n "$AID" ] && [ -n "$BID" ] || { echo "daemon not responding through the tunnel"; exit 1; }
echo "  A=${AID:0:12}…  B=${BID:0:12}…"

# DChat 1:1 topic = sha256 of the SORTED endpoint_id pair joined with ':' (same as `topicFor()` in resources/js/plugins/dchat/lib/topic.js); without the separator the test would use a topic DChat never uses.
TOPIC=$(python3 -c "
import hashlib; ids=sorted(['$AID','$BID'])
print(hashlib.sha256(':'.join(ids).encode()).hexdigest())")
gabung() {
  curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$1\",\"members\":[\"$BID\"]}" >/dev/null
  curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$1\",\"members\":[\"$AID\"]}" >/dev/null
}
# Each section uses its OWN topic: sharing one would count earlier entries and grow the Automerge snapshot.
topic_bagian() { python3 -c "
import hashlib; print(hashlib.sha256(('$TOPIC-'+'$1').encode()).hexdigest())"; }

# ---------------------------------------------------------------- urutan
if run urutan; then
echo
echo "== ORDER: rapid consecutive sends → none lost, none doubled =="
lapor_sabot urutan
# Scenario `online-kirim-cepat-berurutan`. Each put broadcasts the FULL Automerge snapshot, so consecutive sends overwrite each other on the wire; a faulty merge loses messages in the MIDDLE with no error.
N="${N_BURST:-200}"
TU=$(topic_bagian urutan); gabung "$TU"; sleep 10
BASE=$(date +%s000)
LEBAR=$(( N / 10 )); [ "$LEBAR" -lt 1 ] && LEBAR=1
LUBANG=$(( N / 2 ))
sabot urutan && echo "  · sabotage hole: messages $LUBANG..$((LUBANG + LEBAR - 1)) of $N not sent"
KIRIM=0
for n in $(seq 1 "$N"); do
  # Sabotage skips messages in the MIDDLE (a loss at the tail could pass as "not arrived yet"); the range is relative to N so a small N_BURST is still hit.
  if sabot urutan && [ "$n" -ge "$LUBANG" ] && [ "$n" -lt "$((LUBANG + LEBAR))" ]; then continue; fi
  put $A "$TU" "msg:$AID:$((BASE + n))" "{\"text\":\"b$n\"}"
  KIRIM=$((KIRIM + 1))
done
echo "  · $KIRIM messages sent without pause; waiting for convergence"
GOT=0
for i in $(seq 1 60); do
  GOT=$(kunci_n $B "$TU" "msg:")
  [ "${GOT:-0}" -ge "$N" ] 2>/dev/null && break
  sleep 2
done
[ "$GOT" = "$N" ] && ok "B has exactly $N messages (zero lost, zero doubled)" \
  || bad "B has $GOT of $N messages"
# The KEY sets must be identical, not just the counts: equal counts with different content is the likeliest silent failure.
kunci_set $A "$TU" "msg:" > /tmp/dlc_a.log
kunci_set $B "$TU" "msg:" > /tmp/dlc_b.log
# Empty sets are trivially identical, so emptiness must fail first.
NKA=$(grep -c . /tmp/dlc_a.log)
if [ "$NKA" = "0" ]; then
  bad "A itself has no keys — the set comparison tests nothing"
elif diff -q /tmp/dlc_a.log /tmp/dlc_b.log >/dev/null; then
  ok "key sets of A and B identical and non-empty ($NKA keys)"
else
  bad "keys of A and B differ: $(diff /tmp/dlc_a.log /tmp/dlc_b.log | head -3 | tr '\n' ' ')"
fi
fi

# ---------------------------------------------------------------- serempak
if run serempak; then
echo
echo "== CONCURRENT: two simultaneous writers → converge, no overwriting winner =="
lapor_sabot serempak
# Scenario `online-dua-arah-serempak`. Danger: full snapshots overwriting each other; with "last wins" one side writes vanish and neither side notices.
M="${N_SEREMPAK:-100}"
TS=$(topic_bagian serempak); gabung "$TS"; sleep 10
BASE=$(date +%s000)
( for n in $(seq 1 "$M"); do put $A "$TS" "msg:$AID:$((BASE + n))" "{\"text\":\"a$n\"}"; done ) &
PA=$!
( sabot serempak || for n in $(seq 1 "$M"); do put $B "$TS" "msg:$BID:$((BASE + n))" "{\"text\":\"b$n\"}"; done ) &
PB=$!
wait $PA $PB
echo "  · both sides finished writing; waiting for convergence"
for i in $(seq 1 60); do
  NA=$(kunci_n $A "$TS" "msg:"); NB=$(kunci_n $B "$TS" "msg:")
  [ "${NA:-0}" = "$((M * 2))" ] && [ "${NB:-0}" = "$((M * 2))" ] && break
  sleep 2
done
[ "${NA:-0}" = "$((M * 2))" ] && [ "${NB:-0}" = "$((M * 2))" ] \
  && ok "both sides have $((M * 2)) messages (zero overwritten writes)" \
  || bad "did not converge (A=$NA B=$NB, expected $((M * 2)))"
kunci_set $A "$TS" "msg:" > /tmp/dlc_a.log
kunci_set $B "$TS" "msg:" > /tmp/dlc_b.log
NKA=$(grep -c . /tmp/dlc_a.log)
[ "$NKA" != "0" ] && diff -q /tmp/dlc_a.log /tmp/dlc_b.log >/dev/null \
  && ok "key sets of both sides identical and non-empty ($NKA keys)" \
  || bad "key sets differ/empty ($(grep -c . /tmp/dlc_a.log) vs $(grep -c . /tmp/dlc_b.log))"
fi

# ---------------------------------------------------------------- keduanya-mati
if run keduanya-mati; then
echo
echo "== BOTH DOWN: two peers die then both return → converge without loss =="
lapor_sabot keduanya-mati
# Scenario `offline-keduanya-mati`. History must live on DISK, and the topic subscription must re-establish itself after boot.
TM=$(topic_bagian mati); gabung "$TM"; sleep 10
BASE=$(date +%s000)
for n in 1 2 3; do put $A "$TM" "msg:$AID:$((BASE + n))" "{\"text\":\"pra$n\"}"; done
for n in 1 2 3; do put $B "$TM" "msg:$BID:$((BASE + n))" "{\"text\":\"prb$n\"}"; done
sleep 12
SEBELUM=$(kunci_n $A "$TM" "msg:")
$DK stop $CA $CB >/dev/null 2>&1
sabot keduanya-mati && { $DK start $CA >/dev/null 2>&1; sleep 5; $DK exec $CA sh -c 'rm -rf /data/docs' >/dev/null 2>&1; $DK stop $CA >/dev/null 2>&1; }
sleep 5
$DK start $CA $CB >/dev/null 2>&1
tunggu_sehat $A 90 && tunggu_sehat $B 90 || bad "a peer never became healthy again after boot"
sama_id $A "$AID" && sama_id $B "$BID" \
  && ok "identity of both peers survives restart (identity.key persists)" \
  || bad "endpoint_id changed after restart — later assertions invalid"
SESUDAH=0
for i in $(seq 1 45); do
  SESUDAH=$(kunci_n $A "$TM" "msg:")
  [ "${SESUDAH:-0}" -ge "${SEBELUM:-0}" ] 2>/dev/null && [ "${SESUDAH:-0}" -gt 0 ] && break
  sleep 2
done
[ "${SESUDAH:-0}" = "${SEBELUM:-0}" ] && [ "${SEBELUM:-0}" = "6" ] \
  && ok "history of 6 messages intact after both peers restart" \
  || bad "history changed (before=$SEBELUM after=$SESUDAH, expected 6)"
# More important than old history: is the channel ALIVE again, or did only the data survive while the topic subscription never reconnected.
BASE2=$(date +%s000)
put $A "$TM" "msg:$AID:$BASE2" "{\"text\":\"pasca\"}"
PASCA=0
for i in $(seq 1 45); do
  PASCA=$(curl -s "$B/docs/entries?topic=$TM" | q 'int("msg:'$AID':'$BASE2'" in d.get("entries",{}))')
  [ "$PASCA" = "1" ] && break; sleep 2
done
[ "$PASCA" = "1" ] && ok "NEW message after boot crosses (subscription re-established)" \
  || bad "new message did not cross after boot — data survived but channel dead"
fi

# ---------------------------------------------------------------- boot-tertunda
if run boot-tertunda; then
echo
echo "== DELAYED BOOT: receiver fully DOWN when sent to → lands when it boots =="
lapor_sabot boot-tertunda
# Scenario `tutup-daemon-mati-total-lalu-boot`. Unlike `mailbox` in dchat-transport-e2e.sh (receiver only briefly stopped, sender outbox warm), the receiver dies BEFORE the contact was ever built, so this also tests that the sender keeps the deposit for a peer it has not met since boot.
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
K=""
for i in $(seq 1 15); do
  K=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["enc_pubkey"] for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), "")')
  [ -n "$K" ] && [ "$K" != "None" ] && break; sleep 4
done
[ -n "$K" ] && [ "$K" != "None" ] && ok "enc_pubkey of B resolves at A (send prerequisite)" \
  || bad "enc_pubkey of B never resolved — the deposit below is invalid to test"
$DK stop $CB >/dev/null 2>&1; sleep 3
OID="boot-$(date +%s)"
sabot boot-tertunda || curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$OID\",\"payload\":\"{}\"}" >/dev/null
sleep 5
$DK start $CB >/dev/null 2>&1
tunggu_sehat $B 90 || bad "B never became healthy again"
IB=False
for i in $(seq 1 60); do
  IB=$(curl -s "$B/mailbox/inbox?app=dchat" | q 'any(i["id"]=="'$OID'" for i in d.get("items",[]))')
  [ "$IB" = "True" ] && break; sleep 2
done
[ "$IB" = "True" ] && ok "deposit lands durably in B inbox after it boots" \
  || bad "deposit never landed after boot (=$IB)"
fi

# ---------------------------------------------------------------- tutup-cepat
if run tutup-cepat; then
echo
echo "== QUICK CLOSE: sender KILLED right after sending → deposit still follows =="
lapor_sabot tutup-cepat
# Scenario `tutup-pengirim-langsung-tutup`. `docker kill` (SIGKILL), not `stop`: stop allows a flush, and the flush path is exactly what an abrupt app close never takes. An in-memory outbox loses the message without trace.
$DK stop $CB >/dev/null 2>&1; sleep 2
OID="kill-$(date +%s)"
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$OID\",\"payload\":\"{}\"}" >/dev/null
$DK kill $CA >/dev/null 2>&1
sabot tutup-cepat && { $DK start $CA >/dev/null 2>&1; tunggu_sehat $A 90; $DK exec $CA sh -c 'rm -rf /data/outbox /data/mailbox' >/dev/null 2>&1; $DK kill $CA >/dev/null 2>&1; }
echo "  · A killed with SIGKILL, no chance to flush"
$DK start $CA >/dev/null 2>&1; $DK start $CB >/dev/null 2>&1
tunggu_sehat $A 90 && tunggu_sehat $B 90 || bad "peers never became healthy again after SIGKILL"
sama_id $A "$AID" && ok "A survives SIGKILL with the same identity (state not corrupt)" \
  || bad "A did not return with the same identity after SIGKILL"
# 90 x 2 seconds: retry relies on the maintenance tick (60s), so a window under two ticks would redden a correct but slow product.
IB=False
for i in $(seq 1 90); do
  IB=$(curl -s "$B/mailbox/inbox?app=dchat" | q 'any(i["id"]=="'$OID'" for i in d.get("items",[]))')
  [ "$IB" = "True" ] && break; sleep 2
done
[ "$IB" = "True" ] && ok "deposit survives sender SIGKILL and still lands" \
  || bad "deposit lost when the sender was killed (=$IB) — outbox not durable"
fi

# ---------------------------------------------------------------- flap
if run flap; then
echo
echo "== FLAP: repeated network drop/reconnect while writing → eventually converge =="
lapor_sabot flap
# Scenario `relay-flap-intermittent`. `network disconnect` cuts at the right layer: the container keeps running and writing, only the path is lost. Looking for messages written WHILE disconnected that never catch up.
TF=$(topic_bagian flap); gabung "$TF"; sleep 10
BASE=$(date +%s000); TOT=0
for putaran in 1 2 3; do
  $DK network disconnect $NET $CB >/dev/null 2>&1
  for n in 1 2 3; do put $A "$TF" "msg:$AID:$((BASE + putaran * 100 + n))" "{\"text\":\"down$putaran-$n\"}"; TOT=$((TOT + 1)); done
  sleep 4
  sabot flap || $DK network connect $NET $CB >/dev/null 2>&1
  for n in 4 5; do put $A "$TF" "msg:$AID:$((BASE + putaran * 100 + n))" "{\"text\":\"up$putaran-$n\"}"; TOT=$((TOT + 1)); done
  sleep 6
done
sabot flap || $DK network connect $NET $CB >/dev/null 2>&1
echo "  · $TOT messages written across 3 drop/reconnect rounds; waiting for convergence"
GOT=0
for i in $(seq 1 90); do
  GOT=$(kunci_n $B "$TF" "msg:")
  [ "${GOT:-0}" -ge "$TOT" ] 2>/dev/null && break
  sleep 2
done
[ "$GOT" = "$TOT" ] && ok "$TOT messages complete at B — including those written while the path was down" \
  || bad "B has only $GOT of $TOT — some written while down never caught up"
fi

# ---------------------------------------------------------------- pulih
if run pulih; then
echo
echo "== RECOVER: long drop then reconnect → queue flushes & contact resolves again =="
lapor_sabot pulih
# Scenario `relay-pulih-flush`. Unlike `flap`, the drop is LONG enough to pass the liveness threshold (TTL 60s), so B was judged stale at A. Tests that the verdict is revoked and queued messages flow without human action.
TP=$(topic_bagian pulih); gabung "$TP"; sleep 10
$DK network disconnect $NET $CB >/dev/null 2>&1
BASE=$(date +%s000)
for n in $(seq 1 10); do put $A "$TP" "msg:$AID:$((BASE + n))" "{\"text\":\"queued$n\"}"; done
echo "  · 10 messages written while B disconnected; holding the drop 75 seconds (past the liveness TTL of 60s)"
sleep 75
STALE=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((str(c.get("stale", c.get("fail_streak"))) for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), "?")')
echo "  · A verdict on B during the drop: $STALE"
sabot pulih || $DK network connect $NET $CB >/dev/null 2>&1
GOT=0
for i in $(seq 1 90); do
  GOT=$(kunci_n $B "$TP" "msg:")
  [ "${GOT:-0}" -ge 10 ] 2>/dev/null && break
  sleep 2
done
[ "${GOT:-0}" = "10" ] && ok "10 queued messages flow by themselves when the path recovers" \
  || bad "only $GOT of 10 caught up after recovery"
# Recovery that skips the contact directory leaves the nickname as raw hex in the UI even though messages flow.
HIDUP=?
for i in $(seq 1 30); do
  HIDUP=$(curl -s "$A/crdt/contacts" | q 'int(any(c["endpoint_id"]=="'$BID'" for c in d.get("contacts",[])))')
  [ "$HIDUP" = "1" ] && break; sleep 3
done
[ "$HIDUP" = "1" ] && ok "B back in the live contact list of A (stale verdict revoked)" \
  || bad "B still considered dead after the path recovered (=$HIDUP)"
fi

# ---------------------------------------------------------------- skew
if run skew; then
echo
echo "== SKEW: writer ts forwarded AS IS, the kernel does not distort it =="
lapor_sabot skew
# Scenario `edge-clock-skew-urutan`, deliberately narrowed: displayed order comes from frontend `crdtHistory()` (guarded by `npm run test:js`); only provable here is that the kernel does not touch ts, including ts far in the past or future.
TK=$(topic_bagian skew); gabung "$TK"; sleep 10
NOW=$(date +%s000)
MUNDUR=$((NOW - 86400000))   # a day back
MAJU=$((NOW + 86400000))     # a day ahead
GESER=0; sabot skew && GESER=7777
put $A "$TK" "msg:$AID:$((MUNDUR + GESER))" '{"text":"clock-back"}'
put $A "$TK" "msg:$AID:$NOW" '{"text":"now"}'
put $A "$TK" "msg:$AID:$((MAJU + GESER))" '{"text":"clock-ahead"}'
sleep 12
for t in "$MUNDUR:clock back a day" "$NOW:now" "$MAJU:clock ahead a day"; do
  ts="${t%%:*}"; label="${t##*:}"
  ADA=$(curl -s "$B/docs/entries?topic=$TK" | q 'int("msg:'$AID':'$ts'" in d.get("entries",{}))')
  [ "$ADA" = "1" ] && ok "ts $label arrives exactly as-is at B" \
    || bad "ts $label did not arrive / changed by the kernel (=$ADA)"
done
echo "  · display ordering is tested separately: npm run test:js → service.crdtHistory"
fi

# ---------------------------------------------------------------- dual-carry
if run dual-carry; then
echo
echo "== DUAL-CARRY: one message over TWO paths (doc + mailbox) = ONE message =="
lapor_sabot dual-carry
# Scenario `fitur-dual-carry-idempoten`. DChat 1:1 sends twice over different paths to survive one dying (service.js DUAL-CARRY); idempotency rests solely on the identical `msg:{author}:{ts}` key, so that key is what is tested, including its broken version.
TD=$(topic_bagian dual); gabung "$TD"; sleep 10
TSM=$(date +%s000)
TS2=$TSM; sabot dual-carry && TS2=$((TSM + 3))
put $A "$TD" "msg:$AID:$TSM" '{"text":"hello two paths"}'
sleep 3
# Second path: in production it arrives via mailbox and is folded with the same key; here it is written straight to the doc because the KEY is under test (mailbox transport has `boot-tertunda`).
put $A "$TD" "msg:$AID:$TS2" '{"text":"hello two paths"}'
sleep 12
N1=$(kunci_n $B "$TD" "msg:")
[ "$N1" = "1" ] && ok "two paths → exactly 1 message key at the receiver (idempotent)" \
  || bad "$N1 message keys for one message — the user would see it doubled"
fi

# ---------------------------------------------------------------- dedupe
if run dedupe; then
echo
echo "== DEDUPE: a repeatedly delivered deposit stays ONE in the inbox =="
lapor_sabot dedupe
# Scenario `edge-dedupe-pesan-ganda`. Redelivery is normal (reconnect, retry, maintenance tick); each delivery must not add a row. Dedupe relies on the deposit `id`, so the broken version is a different id per send.
OID="dup-$(date +%s)"
for n in 1 2 3; do
  ID="$OID"; sabot dedupe && ID="$OID-$n"
  curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
    -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$ID\",\"payload\":\"{}\"}" >/dev/null
  sleep 2
done
sleep 15
CNT=$(curl -s "$B/mailbox/inbox?app=dchat" | q 'sum(1 for i in d.get("items",[]) if i["id"].startswith("'$OID'"))')
[ "$CNT" = "1" ] && ok "3x delivery of the same id → 1 inbox item" \
  || bad "$CNT items for one deposit (expected 1)"
# Then a drop/reconnect, which triggers redelivery from the outbox: here the retry machine repeats, not the caller.
$DK network disconnect $NET $CB >/dev/null 2>&1; sleep 5
$DK network connect $NET $CB >/dev/null 2>&1; sleep 25
CNT2=$(curl -s "$B/mailbox/inbox?app=dchat" | q 'sum(1 for i in d.get("items",[]) if i["id"].startswith("'$OID'"))')
[ "$CNT2" = "$CNT" ] && ok "reconnect adds no copy (still $CNT2)" \
  || bad "reconnect duplicated the deposit ($CNT → $CNT2)"
fi

# ---------------------------------------------------------------- reaksi-cabut
if run reaksi-cabut; then
echo
echo "== REACTION REVOKE: the revoke crosses, and catches up if the peer is down =="
lapor_sabot reaksi-cabut
# Overwriting re-react is proven; REVOKE (key delete) and its backfill while the receiver is offline are not. Deletion is the easiest CRDT change to lose: absence has no wire form, so "unchanged" and "deleted" are easily confused.
TR=$(topic_bagian reaksi); gabung "$TR"; sleep 10
TSM=$(date +%s000)
put $A "$TR" "msg:$AID:$TSM" '{"text":"reacted to"}'
put $B "$TR" "react:$AID:$TSM:$BID" "👍" ; sleep 10
R1=$(curl -s "$A/docs/entries?topic=$TR" | q 'd.get("entries",{}).get("react:'$AID':'$TSM':'$BID'","")')
[ "$R1" = "👍" ] && ok "reaction arrives at A" || bad "reaction did not arrive (=$R1)"
# Revoke while A is UP.
sabot reaksi-cabut || curl -s -XPOST $B/docs/delete -H 'content-type: application/json' \
  -d "{\"topic\":\"$TR\",\"key\":\"react:$AID:$TSM:$BID\"}" >/dev/null
sleep 12
R2=$(kunci_n $A "$TR" "react:")
[ "${R2:-1}" = "0" ] && ok "reaction revoke crosses (key really gone at A)" \
  || bad "reaction still at A after revoke (=$R2) — revoke not sent"
# Revoke while A is DOWN → must catch up by itself when A returns, not wait for the next reaction.
put $B "$TR" "react:$AID:$TSM:$BID" "🎉" ; sleep 10
$DK stop $CA >/dev/null 2>&1; sleep 3
sabot reaksi-cabut || curl -s -XPOST $B/docs/delete -H 'content-type: application/json' \
  -d "{\"topic\":\"$TR\",\"key\":\"react:$AID:$TSM:$BID\"}" >/dev/null
$DK start $CA >/dev/null 2>&1
tunggu_sehat $A 90 || bad "A never became healthy again"
R3=1
for i in $(seq 1 45); do
  R3=$(kunci_n $A "$TR" "react:")
  [ "${R3:-1}" = "0" ] && break; sleep 2
done
[ "${R3:-1}" = "0" ] && ok "revoke while A down still catches up when A returns (backfill)" \
  || bad "reaction came back after A booted (=$R3) — deletion lost in backfill"
fi

# ---------------------------------------------------------------- putmany
if run putmany; then
echo
echo "== PUTMANY: many keys, ONE save + ONE broadcast =="
lapor_sabot putmany
# Why: the doc wire is a FULL Automerge snapshot per write, so N keys via N /docs/put calls means N ever-larger serializations (quadratic); measured on the VPS a full peer hit 116% CPU against 0.1-0.3% for a plain p2pd.
# Honest limit: "only one serialization" cannot be proven from outside. Proven: (1) result identical to one-by-one, (2) crosses to the peer, (3) wall time far smaller; (3) is printed, not asserted, since the VPS is shared.
TPM=$(topic_bagian putmany); gabung "$TPM"; sleep 10
# 100 = MAX_PUT_MANY in the kernel, set by event bus capacity (512), not write cost (see daemons/p2p/src/doc.rs).
NPM="${N_PUTMANY:-100}"
BASEPM=$(date +%s000)

# Old path: one by one, timed.
T0=$(date +%s)
for n in $(seq 1 "$NPM"); do
  put $A "$TPM" "satu:$AID:$((BASEPM + n))" "{\"text\":\"satuan $n\"}" >/dev/null || true
done
T1=$(date +%s)
SATUAN=$((T1 - T0))

# Batch path: everything in one request.
BDPM=$(mktemp "/tmp/dlc_pm.XXXXXX")
python3 - "$TPM" "$AID" "$BASEPM" "$NPM" > "$BDPM" <<'PYPM'
import sys, json
topic, aid, base, n = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
entries = [{"key": f"batch:{aid}:{base + i}", "value": json.dumps({"text": f"batch {i}"})}
           for i in range(1, n + 1)]
sys.stdout.write(json.dumps({"topic": topic, "entries": entries}))
PYPM
# Sabotage: send EMPTY entries; the daemon rejects it and every assertion below must go red.
sabot putmany && echo '{"topic":"'"$TPM"'","entries":[]}' > "$BDPM"
T2=$(date +%s)
RPM=$(curl -s -XPOST $A/docs/put_many -H 'content-type: application/json' --data-binary @"$BDPM")
T3=$(date +%s)
BATCH=$((T3 - T2)); rm -f "$BDPM"

echo "  · wall time: $NPM single = ${SATUAN}s, $NPM batch = ${BATCH}s"
NB=$(echo "$RPM" | q 'd.get("written",0)')
[ "${NB:-0}" = "$NPM" ] && ok "put_many reports $NPM keys written" \
  || bad "put_many reports written=$NB (expected $NPM) — answer: $RPM"
KA=$(kunci_n $A "$TPM" "batch:")
[ "${KA:-0}" = "$NPM" ] && ok "A really stores $NPM batch keys" \
  || bad "A has only ${KA:-0} of $NPM batch keys"
# Crossing to B: batch must not be a path that forgets to broadcast.
KB=0
for i in $(seq 1 45); do
  KB=$(kunci_n $B "$TPM" "batch:")
  [ "${KB:-0}" = "$NPM" ] && break; sleep 2
done
[ "${KB:-0}" = "$NPM" ] && ok "B receives $NPM batch keys via gossip" \
  || bad "B has only ${KB:-0} of $NPM batch keys — batch not broadcast"
# The first key content must be intact, not just the count matching.
V1=$(curl -s "$A/docs/entries?topic=$TPM" | q 'json.loads(d["entries"]["batch:'$AID':'$((BASEPM + 1))'"])["text"]')
[ "$V1" = "batch 1" ] && ok "batch key content intact (not just the count matching)" \
  || bad "first batch key content = '$V1' (expected 'batch 1')"
fi

# ---------------------------------------------------------------- lupakan-topic
if run lupakan-topic; then
echo
echo "== FORGET-TOPIC: delete the per-topic doc, and it must NOT come back =="
lapor_sabot lupakan-topic
# Scenarios `kontak-rename-remove-pin` + `grup-hapus-lokal-tak-resurrect`. The real defect: deleting a contact dropped the contact but left the conversation doc, so the next reload rebuilt the row from the doc list with a raw hex endpoint_id.
# Three silent failure points tested: (1) the file is really gone, (2) it stays gone AFTER restart (subscribe-from-disk does not revive it), (3) a neighbour still holding a copy does not refill it.
TLU=$(topic_bagian lupakan); gabung "$TLU"; sleep 10
BASELU=$(date +%s000)
for n in 1 2 3 4 5; do put $A "$TLU" "msg:$AID:$((BASELU + n))" "{\"text\":\"riwayat $n\"}"; done
sleep 12
# B must hold it too, otherwise "neighbour does not revive it" tests nothing.
SEB=$(kunci_n $B "$TLU" "msg:")
[ "${SEB:-0}" = "5" ] && ok "precondition: B holds 5 messages (something can revive it)" \
  || bad "precondition failed — B has only ${SEB:-0}/5, the revival test is hollow"
SEA=$(kunci_n $A "$TLU" "msg:")
[ "${SEA:-0}" = "5" ] || bad "precondition failed — A has only ${SEA:-0}/5 before forgetting"

sabot lupakan-topic || curl -s -XPOST $A/docs/forget -H 'content-type: application/json' \
  -d "{\"topic\":\"$TLU\"}" >/dev/null
sleep 3
SSD=$(curl -s "$A/docs" | q 'sum(1 for x in d.get("docs",[]) if x.get("topic")=="'$TLU'")')
[ "${SSD:-1}" = "0" ] && ok "topic gone from GET /docs after forget" \
  || bad "topic still listed in GET /docs (=$SSD) — the sidebar would rebuild it"
SKA=$(kunci_n $A "$TLU" "msg:")
[ "${SKA:-1}" = "0" ] && ok "history empty at A" || bad "A still holds ${SKA} messages"

# Wait: if the subscription was not really removed, B refills it within this window.
sleep 25
SKA2=$(kunci_n $A "$TLU" "msg:")
[ "${SKA2:-1}" = "0" ] && ok "neighbour still holding a copy does NOT revive it" \
  || bad "history refilled from B (=$SKA2) — its gossip subscription was not removed"

# Restart: the likeliest reviver is subscribe-from-disk at boot.
$DK restart $CA >/dev/null 2>&1
tunggu_sehat $A 90 || bad "A never became healthy again after restart"
sama_id $A "$AID" && ok "A identity unchanged after restart (assertions below valid)" \
  || bad "A endpoint_id changed — this container is not the one tested"
sleep 20
SKA3=$(kunci_n $A "$TLU" "msg:")
[ "${SKA3:-1}" = "0" ] && ok "still gone after daemon restart" \
  || bad "history came back after restart (=$SKA3) — resubscribe-from-disk revived it"

# A NEW message must rebuild the conversation (deleting history is local, not blocking the person).
# Pinned limit: the doc is a CRDT and the peer holds the full copy, so once the topic is joined again catch-up pulls it back: A ends with the 5 OLD messages + 1 new, not 1. Deletion is real (three assertions above, across restart) but does NOT survive a resumed conversation. If a persistent tombstone is ever added, this assertion goes RED first.
gabung "$TLU"; sleep 8
BARU=$(date +%s000)
put $B "$TLU" "msg:$BID:$BARU" '{"text":"hello again"}'
SKA4=0
for i in $(seq 1 45); do
  SKA4=$(kunci_n $A "$TLU" "msg:")
  [ "${SKA4:-0}" != "0" ] && break; sleep 2
done
BARU_ADA=$(curl -s "$A/docs/entries?topic=$TLU" | q 'int("msg:'$BID':'$BARU'" in d.get("entries",{}))')
[ "${BARU_ADA:-0}" = "1" ] && ok "NEW message lands — a deleted conversation can start again" \
  || bad "new message from B never reached A after forget — the conversation is permanently dead"
[ "${SKA4:-0}" = "6" ] && ok "PINNED LIMIT: old history (5) comes back from the copy at B + 1 new message = 6 — deletion survives restart, NOT a resumed conversation" \
  || bad "message count after being greeted again = ${SKA4} (current contract: 6) — deletion behaviour changed, review the delete-contact dialog text"
fi

echo
echo "== SUMMARY: $LULUS passed, $GAGAL failed =="
[ -n "$PALSU" ] && echo "   (PALSU=$PALSU active — the RED results above are expected)"
[ "$LULUS" = "0" ] && [ "$GAGAL" = "0" ] && { echo "   ZERO assertions ran — that is a FAILURE, not a pass"; exit 1; }
echo "Cleanup: $DK rm -f $CA $CB && $DK network rm $NET"
exit $([ $GAGAL -eq 0 ] && echo 0 || echo 1)
