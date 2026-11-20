#!/bin/bash
# DChat cross-peer transport regression: two bare p2pd daemons (kernel only, no Laravel/browser)
# on the kemenpora-dev VPS. Covers live propagation, 1:1 mailbox survival, blob custody and ghost pruning.
# Bare kernel on purpose: each assertion points at one layer. This script does NOT test the DChat UI.
#
# Usage:
#   bash plugins/DChat/harness/dchat-transport-e2e.sh [--only=SECTION]
#   sections: live | gemuk | penjaga | grup | sentinel | sentinel-tunda | sentinel-campur
#             | restart-doc | mailbox | inbox | tahan | ghost | custody | dorong-feed | kuota
#
# Red/green proofs (IMG selects the daemon image):
#   sentinel-tunda   IMG=p2pd:tarik-lama -> RED,  IMG=p2pd:lv -> GREEN
#   sentinel         IMG=p2pd:sentinel-lama -> RED, IMG=p2pd:lv -> GREEN
#   inbox            IMG=p2pd:inbox-lama -> RED (/mailbox/inbox 404), IMG=p2pd:lv -> GREEN
#   penjaga          IMG=p2pd:lv-lama -> RED, IMG=p2pd:lv-fix -> GREEN
#   sentinel-campur  needs a second image holding the pre-sentinel build; PEER_LAMA="3 5" picks which peers use it:
#                      git archive 2f05bf4 daemons/p2p | tar -x -C /tmp/old-src
#                      docker --context kemenpora-dev build -t p2pd:pre-sentinel \
#                        -f /tmp/old-src/daemons/p2p/Dockerfile /tmp/old-src/daemons/p2p
#
# Env required for two sections, otherwise they pass without testing anything:
#   inbox   P2P_MAILBOX_INBOX_PER_SENDER_BYTES=200000 (mailbox envelopes cap at 512KB and ciphertext
#           serializes as a JSON number array, so payloads above ~120KB never land)
#   kuota   P2P_BLOB_MAX_BYTES=6291456 P2P_BLOB_GRACE_MS=0 P2P_BLOB_TTL_SECS=0 P2P_BLOB_TICK_SECS=20
#
# MEASUREMENT RULE: "live" is read ONLY from the `msgs_data_recv` delta on the RECEIVER. The sender's
# `msgs_data_sent` is invalid (iroh-gossip bumps it before bytes hit the wire); `/topics` is our own
# bookkeeping and `/docs/entries` cannot separate live from catch-up.
#
# Prerequisite (once): docker --context kemenpora-dev build -t p2pd:lv -f daemons/p2p/Dockerfile daemons/p2p
# This script starts/stops its own containers and opens the SSH tunnel.
# --allow-origin must not be '*': tower-http panics at boot on a wildcard origin.
set -uo pipefail

DK="docker --context kemenpora-dev"
HOST=root@72.62.122.22
# IMG is a variable so red-then-green proofs can be repeated.
IMG="${IMG:-p2pd:lv}"
A=http://127.0.0.1:13141
B=http://127.0.0.1:13142
# Third peer for `custody`: held bytes need three parties (sender, holder, recipient).
C=http://127.0.0.1:13143
CA=lvpeer-a; CB=lvpeer-b; CC=lvpeer-c
ONLY="${1:---only=semua}"; ONLY="${ONLY#--only=}"
LULUS=0; GAGAL=0

ok()  { echo "  ✓ $1"; LULUS=$((LULUS+1)); }
bad() { echo "  ✗ $1"; GAGAL=$((GAGAL+1)); }
run() { case "$ONLY" in semua|"$1") return 0;; *) return 1;; esac; }

# JSON helper lives in a separate .py file: f-string quoting inside `python3 -c` failed silently.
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

# /docs/put body builder; the value is random hex because Automerge compresses repeated values.
PYPUT=$(mktemp); cat > "$PYPUT" <<'PY'
import sys, json, os
topic, key, n = sys.argv[1], sys.argv[2], int(sys.argv[3])
sys.stdout.write(json.dumps({"topic": topic, "key": key, "value": os.urandom((n + 1) // 2).hex()[:n]}))
PY

# ---------------------------------------------------------------- gossip instrumentation
gsnap() {   # → "sent recv sent_size recv_size neighbor_up neighbor_down"
  curl -s --max-time 10 "$1/gossip/stats" | q '" ".join(str(d[k]) for k in
    ("msgs_data_sent","msgs_data_recv","msgs_data_sent_size","msgs_data_recv_size",
     "neighbor_up","neighbor_down"))'
}
recv_of() { gsnap "$1" | cut -d' ' -f2; }
ndown_of() { gsnap "$1" | cut -d' ' -f6; }
# Size of the snapshot actually broadcast; runtime_dir is the parent of --identity (/data here).
docsize() { $DK exec "$1" stat -c%s "/data/docs/$2.automerge" 2>/dev/null || echo -1; }

# Wait until the receiver actually RECEIVES gossip bytes -> "delta seconds"
wait_recv() {  # $1=url penerima  $2=baseline recv  $3=batas detik
  local i now
  for i in $(seq 1 "$3"); do
    now=$(recv_of "$1")
    if [ "${now:-0}" -gt "${2:-0}" ] 2>/dev/null; then echo "$((now - $2)) $i"; return 0; fi
    sleep 1
  done
  echo "0 $3"; return 1
}

# One put plus its verdict -> "delta seconds entry sz"
probe_put() {  # $1=url penulis $2=container penulis $3=url pengukur $4=topic $5=key $6=byte $7=batas
  local base rd
  base=$(recv_of "$3")
  python3 "$PYPUT" "$4" "$5" "$6" > /tmp/dte_put.json
  curl -s -XPOST "$1/docs/put" -H 'content-type: application/json' \
    --data-binary @/tmp/dte_put.json >/dev/null
  rd=$(wait_recv "$3" "$base" "$7")
  echo "$rd $(curl -s "$3/docs/entries?topic=$4" | q 'sum(1 for k in d.get("entries",{}) if k=="'$5'")') $(docsize "$2" "$4")"
}

# SP = SSE listener PID; guard against empty: `kill 0` signals the whole process group.
SP=""
cleanup() { [ -n "$SP" ] && { kill "$SP"; wait "$SP"; } 2>/dev/null; rm -f "$PYQ" "$PYPUT"; }
trap cleanup EXIT

# Section `grup` needs a bigger swarm; extra peers start only when it runs. GRUP_N=5 is the clean
# comparison because N=8 sits exactly on CATCH_UP_PEER_CAP/CATCH_UP_CONCURRENCY (fabric.rs).
GRUP_N="${GRUP_N:-8}"
LETTERS=(a b c d e f g h)
NPEER=3
run grup && NPEER=$GRUP_N
run sentinel && NPEER=$GRUP_N
run sentinel-tunda && NPEER=$GRUP_N
run sentinel-campur && NPEER=$GRUP_N

# Section `sentinel-campur` mixes two kernel versions; PEER_LAMA lists the peer indexes on the old image.
IMG_OLD="${IMG_OLD:-p2pd:pre-sentinel}"
PEER_LAMA="${PEER_LAMA:-3 5}"
run sentinel-campur || PEER_LAMA=""
img_utk() {  # $1 = peer index -> image name
  local i
  for i in $PEER_LAMA; do [ "$i" = "$1" ] && { echo "$IMG_OLD"; return; }; done
  echo "$IMG"
}
PEERS=(); FWD=()
for i in $(seq 0 $((NPEER - 1))); do
  PEERS+=("lvpeer-${LETTERS[$i]}:$((13141 + i))")
  FWD+=(-L "$((13141 + i)):127.0.0.1:$((13141 + i))")
done

echo "== Preparing $NPEER peers on the VPS (image $IMG${PEER_LAMA:+, old=$IMG_OLD for peers $PEER_LAMA}) =="
$DK network create lvdiag >/dev/null 2>&1
$DK rm -f "${LETTERS[@]/#/lvpeer-}" >/dev/null 2>&1
IDX=-1
for n in "${PEERS[@]}"; do
  c="${n%%:*}"; p="${n##*:}"; IDX=$((IDX + 1)); PIMG=$(img_utk "$IDX")
  [ "$PIMG" != "$IMG" ] && echo "  peer $IDX ($c) uses the OLD image: $PIMG"
  $DK run -d --name "$c" --network lvdiag -p 127.0.0.1:$p:3040 \
    -e RUST_LOG="${RUST_LOG_P2PD:-info,iroh_gossip=debug}" \
    -e P2P_LIVENESS_TTL_MS=60000 -e P2P_LIVENESS_GRACE_MS=30000 \
    -e P2P_LIVENESS_FAIL_STREAK=2 \
    -e P2P_BLOB_MAX_BYTES="${P2P_BLOB_MAX_BYTES:-}" \
    -e P2P_BLOB_TTL_SECS="${P2P_BLOB_TTL_SECS:-}" \
    -e P2P_BLOB_GRACE_MS="${P2P_BLOB_GRACE_MS:-}" \
    -e P2P_BLOB_ADOPT_GRACE_MS="${P2P_BLOB_ADOPT_GRACE_MS:-}" \
    -e P2P_BLOB_TICK_SECS="${P2P_BLOB_TICK_SECS:-}" \
    -e P2P_MAILBOX_INBOX_MAX_BYTES="${P2P_MAILBOX_INBOX_MAX_BYTES:-}" \
    -e P2P_MAILBOX_INBOX_PER_SENDER_BYTES="${P2P_MAILBOX_INBOX_PER_SENDER_BYTES:-}" \
    "$PIMG" --addr 0.0.0.0:3040 --identity /data/identity.key \
    --allow-origin http://localhost:5758 >/dev/null
done
# Kill the old tunnel first or ssh fails to bind; match on the FORWARD argument, not flag order.
pkill -f "13141:127.0.0.1:13141" 2>/dev/null; sleep 1
ssh -f -N -o ExitOnForwardFailure=yes "${FWD[@]}" $HOST || exit 1
sleep 10

AID=$(curl -s $A/identity | q 'd["endpoint_id"]')
BID=$(curl -s $B/identity | q 'd["endpoint_id"]')
CID=$(curl -s $C/identity | q 'd["endpoint_id"]')
[ -n "$AID" ] && [ -n "$BID" ] && [ -n "$CID" ] || { echo "daemon did not answer through the tunnel"; exit 1; }
echo "  A=${AID:0:12}…  B=${BID:0:12}…  C=${CID:0:12}…"
$DK logs $CA 2>&1 | grep -a "liveness policy" | tail -1 | sed 's/^/  /'
# Blob policy is printed too so a stale binary is distinguishable from a failing fix.
$DK logs $CA 2>&1 | grep -a "blob quota policy" | tail -1 | sed 's/^/  /'

# URL + endpoint_id of ALL running peers.
URLS=(); EIDS=()
for i in $(seq 0 $((NPEER - 1))); do
  u="http://127.0.0.1:$((13141 + i))"
  URLS+=("$u"); EIDS+=("$(curl -s $u/identity | q 'd["endpoint_id"]')")
done

# DChat 1:1 topic = sha256 of the sorted endpoint_ids joined by ':' (`topicFor()` in the dchat frontend lib/topic.js).
TOPIC=$(python3 -c "
import hashlib; ids=sorted(['$AID','$BID'])
print(hashlib.sha256(':'.join(ids).encode()).hexdigest())")

# ---------------------------------------------------------------- live
if run live; then
echo
echo "== LIVE: message/receipt/reaction propagate instantly (not catch-up) =="
curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$AID\"]}" >/dev/null
sleep 12   # catch-up subscribe finishes here; anything after is realtime push

SSE=/tmp/dte_b.log; : > $SSE
curl -sN --max-time 45 $B/events > $SSE & SP=$!; sleep 3
M="m$(date +%s)"
curl -s -XPOST $A/docs/put -H 'content-type: application/json' \
  -d "{\"topic\":\"$TOPIC\",\"key\":\"msg:$M\",\"value\":\"{\\\"text\\\":\\\"halo\\\"}\"}" >/dev/null
for i in $(seq 1 20); do grep -q "$M" $SSE && break; sleep 1; done
{ kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
grep -q "$M" $SSE && ok "B got SSE frame msg:$M (realtime push)" || bad "B got no frame within 20s"
G=$(curl -s "$B/docs/entries?topic=$TOPIC" | q 'sum(1 for k in d.get("entries",{}) if "'$M'" in k)')
[ "$G" = "1" ] && ok "message stored in B's store" || bad "B store lacks msg (=$G)"

SSE2=/tmp/dte_a.log; : > $SSE2
curl -sN --max-time 45 $A/events > $SSE2 & SP=$!; sleep 3
M2="r$(date +%s)"
curl -s -XPOST $B/docs/put -H 'content-type: application/json' \
  -d "{\"topic\":\"$TOPIC\",\"key\":\"msg:$M2\",\"value\":\"{\\\"text\\\":\\\"balas\\\"}\"}" >/dev/null
for i in $(seq 1 20); do grep -q "$M2" $SSE2 && break; sleep 1; done
{ kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
grep -q "$M2" $SSE2 && ok "reverse direction B→A is live too" || bad "reverse direction did not arrive"

curl -s -XPOST $B/docs/put -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"key\":\"receipt:$M:$BID\",\"value\":\"1\"}" >/dev/null
curl -s -XPOST $B/docs/put -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"key\":\"react:$M:$BID\",\"value\":\"👍\"}" >/dev/null
sleep 8
R=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'sum(1 for k in d.get("entries",{}) if k.startswith(("receipt:","react:")))')
[ "${R:-0}" -ge 2 ] 2>/dev/null && ok "receipt+reaction reached A (=$R)" || bad "receipt/reaction did not arrive (=$R)"

# One reaction per person: same key -> LWW overwrites instead of stacking.
curl -s -XPOST $B/docs/put -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"key\":\"react:$M:$BID\",\"value\":\"🎉\"}" >/dev/null
sleep 8
V=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'd.get("entries",{}).get("react:'$M':'$BID'","")')
N=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'sum(1 for k in d.get("entries",{}) if k.startswith("react:'$M':"))')
[ "$V" = "🎉" ] && [ "$N" = "1" ] && ok "re-react OVERWRITES (1 key)" || bad "re-react did not overwrite (v=$V n=$N)"

# Second evidence independent of our own presence bookkeeping: iroh-gossip actor metrics.
echo "  gossip A sent/recv = $(curl -s $A/gossip/stats | q 'str(d["msgs_data_sent"])+"/"+str(d["msgs_data_recv"])')"
echo "  gossip B sent/recv = $(curl -s $B/gossip/stats | q 'str(d["msgs_data_sent"])+"/"+str(d["msgs_data_recv"])')"
fi

# ---------------------------------------------------------------- gemuk
if run gemuk; then
echo
echo "== GEMUK: up to what size does a gossip broadcast stay LIVE? =="
# catch-up ALPN always patches, so /docs/entries looks right at any size; we look for the threshold
# where bytes stop flowing via gossip. write_and_broadcast sends the FULL snapshot, so snapshot size (SZ)
# decides, not value size (S).
STAMP=$(date +%s)

# Control channel on a separate topic, EPHEMERAL mode: docs/put accumulates state and would poison
# the control by growing past the threshold being measured.
CTRL=$(python3 -c "import hashlib;print(hashlib.sha256(b'gemuk-ctrl-$STAMP').hexdigest())")
curl -s -XPOST $A/topics/subscribe -H 'content-type: application/json' \
  -d "{\"topic\":\"$CTRL\",\"mode\":\"ephemeral\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/topics/subscribe -H 'content-type: application/json' \
  -d "{\"topic\":\"$CTRL\",\"mode\":\"ephemeral\",\"members\":[\"$AID\"]}" >/dev/null
sleep 12

ctrl_hidup() {  # -> 0 if the control channel still delivers live
  local base r
  base=$(recv_of $B)
  curl -s -XPOST $A/topics/publish -H 'content-type: application/json' \
    -d "{\"topic\":\"$CTRL\",\"payload\":\"aGlkdXA=\"}" >/dev/null
  r=$(wait_recv $B "$base" 20)
  [ "$(echo "$r" | cut -d' ' -f1)" != "0" ]
}
GEMUK_SAH=1
ctrl_hidup && ok "control channel A→B alive before the ladder starts" \
  || { bad "control channel never alive — whole gemuk section INVALID"; GEMUK_SAH=0; }

# Bisection runs on S (the lever); SZ is only REPORTED since it is Automerge-compressed.
SLO=0; SHI=0        # largest live S / smallest failing S
LO=0; HI=0          # matching SZ
tangga() {    # $1 = value size (bytes)
  local S=$1 T r delta detik entry sz nd0 nd1 sisa tries=0
  # Wait for the channel to recover first: an oversized put kills neighbor connections, so the
  # next rung would read DROP from leftover damage rather than size.
  local t_mulai; t_mulai=$(date +%s)
  until ctrl_hidup; do
    tries=$((tries + 1))
    if [ $tries -ge 12 ]; then
      echo "  · S=$S SKIPPED — control channel did not recover within $(( $(date +%s) - t_mulai ))s"; return 1
    fi
    sleep 10
  done
  [ $tries -gt 0 ] && echo "      (channel recovered after $(( $(date +%s) - t_mulai ))s)"
  T=$(python3 -c "import hashlib;print(hashlib.sha256(b'gemuk-$S-$STAMP').hexdigest())")
  curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$T\",\"members\":[\"$BID\"]}" >/dev/null
  curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$T\",\"members\":[\"$AID\"]}" >/dev/null
  sleep 12
  nd0=$(ndown_of $B)
  r=$(probe_put $A $CA $B "$T" "pad" "$S" 20)
  delta=$(echo "$r" | cut -d' ' -f1); detik=$(echo "$r" | cut -d' ' -f2)
  entry=$(echo "$r" | cut -d' ' -f3); sz=$(echo "$r" | cut -d' ' -f4)
  nd1=$(ndown_of $B)
  if [ "$delta" != "0" ]; then
    SLO=$S; LO=$sz
    printf "  · S=%-9s SZ=%-9s LIVE-OK (recv+%s in %ss)\n" "$S" "$sz" "$delta" "$detik"
  else
    SHI=$S; HI=$sz
    if ctrl_hidup; then sisa="control channel STILL alive → the large message itself was dropped"
    else sisa="control channel DIED TOO → neighbor connection broke"; fi
    printf "  · S=%-9s SZ=%-9s GOSSIP-DROP (entry=%s ndown %s→%s) %s\n" \
      "$S" "$sz" "$entry" "$nd0" "$nd1" "$sisa"
    [ "$entry" = "1" ] && echo "      ↳ content STILL arrived — patched by catch-up, not gossip"
    return 1
  fi
}

[ "$GEMUK_SAH" = "1" ] && for S in 512 1024 2048 4096 8192 65536; do tangga $S || break; done

if [ "$SHI" != "0" ] && [ "$SLO" != "0" ]; then
  echo "  · THRESHOLD bracketed: SZ $LO bytes still live, SZ $HI bytes dropped"
  echo "    (iroh-gossip DEFAULT_MAX_MESSAGE_SIZE = 4096 lies between;"
  echo "     write_frame rejects frames at or above that limit)"
  # No bisection on purpose: one oversized put kills neighbor connections and they never recover,
  # so later rungs would measure leftover damage, not size.
  bad "gossip broadcast stopped being live at SZ between $LO and $HI bytes, and the connection never recovered"
elif [ "$SHI" = "0" ]; then
  ok "every rung up to S=64KB stayed LIVE-OK — the 4096 limit hypothesis is REFUTED"
fi

echo "  · sender log (look for TooLarge / dropped connection):"
$DK logs --since 300s $CA 2>&1 | grep -aiE "too large|toolarge|send loop|connection.*(clos|lost|err)" | tail -5 | sed 's/^/      /'
fi

# ---------------------------------------------------------------- penjaga
if run penjaga; then
echo
echo "== PENJAGA: one oversized write must not kill the channel to neighbors =="
# Short red→green proof (gemuk takes ~20 min, this ~3). Gossip recv_delta is deliberately NOT an
# assertion: after the fix oversized snapshots are not broadcast, so delta 0 is the wanted behavior.
PSTAMP=$(date +%s)
PCTRL=$(python3 -c "import hashlib;print(hashlib.sha256(b'penjaga-ctrl-$PSTAMP').hexdigest())")
curl -s -XPOST $A/topics/subscribe -H 'content-type: application/json' \
  -d "{\"topic\":\"$PCTRL\",\"mode\":\"ephemeral\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/topics/subscribe -H 'content-type: application/json' \
  -d "{\"topic\":\"$PCTRL\",\"mode\":\"ephemeral\",\"members\":[\"$AID\"]}" >/dev/null
# Bidirectional contacts: the directed push greets the peer over ALPN, so it must be known.
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
sleep 14

pctrl_hidup() {
  local base r
  base=$(recv_of $B)
  curl -s -XPOST $A/topics/publish -H 'content-type: application/json' \
    -d "{\"topic\":\"$PCTRL\",\"payload\":\"aGlkdXA=\"}" >/dev/null
  r=$(wait_recv $B "$base" 20)
  [ "$(echo "$r" | cut -d' ' -f1)" != "0" ]
}
pctrl_hidup && ok "precondition: control channel alive before the oversized write" \
  || bad "precondition failed — results below are invalid"

PT=$(python3 -c "import hashlib;print(hashlib.sha256(b'penjaga-$PSTAMP').hexdigest())")
curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$PT\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$PT\",\"members\":[\"$AID\"]}" >/dev/null
sleep 12

R=$(probe_put $A $CA $B "$PT" "besar" 8192 20)
echo "  · 8KB write → SZ=$(echo "$R" | cut -d' ' -f4) bytes, gossip recv_delta=$(echo "$R" | cut -d' ' -f1) (informational, not an assertion)"

# ASSERTION 1: collateral damage (neighbor connections dropped for ALL topics, no recovery).
if pctrl_hidup; then ok "control channel SURVIVED the oversized write"
else bad "control channel DEAD — one oversized write cut gossip to the neighbor"; fi

# ASSERTION 2: content still arrives, carried by the directed push (merge-sync), not gossip.
GOT=0
for i in $(seq 1 20); do
  [ "$(curl -s "$B/docs/entries?topic=$PT" | q 'sum(1 for k in d.get("entries",{}) if k=="besar")')" = "1" ] \
    && { GOT=$i; break; }
  sleep 3
done
[ "$GOT" != "0" ] && ok "oversized write content ARRIVED at B (t+$((GOT * 3))s)" \
  || bad "oversized write content never arrived within 60s"
fi

# ---------------------------------------------------------------- dorong-feed
if run dorong-feed; then
echo
echo "== DORONG-FEED: oversized feed event arrives WITHOUT any catch-up =="
# No catch-up runs here at all: one append, then silence. If it arrives, the directed push works.
FSTAMP=$(date +%s)
FEED=$(python3 -c "import hashlib;print(hashlib.sha256(b'dorong-$FSTAMP').hexdigest())")
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
sleep 6
curl -s -XPOST $A/feed/subscribe -H 'content-type: application/json' -d "{\"feed_id\":\"$FEED\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/feed/subscribe -H 'content-type: application/json' -d "{\"feed_id\":\"$FEED\",\"members\":[\"$AID\"]}" >/dev/null
sleep 14

fcount() { curl -s "$1/feed/inventory?feed_id=$FEED" | q 'len(d.get("inventory", d.get("events", [])))'; }
echo "  · initial inventory: A=$(fcount $A) B=$(fcount $B)"

# ~6KB > GOSSIP_PAYLOAD_LIMIT -> must go via directed push, not gossip.
python3 -c "
import base64,json,os,sys
sys.stdout.write(json.dumps({'feed_id':'$FEED','app':'uji','payload':base64.b64encode(os.urandom(6000)).decode()}))" \
  > /tmp/dte_feed.json
curl -s -XPOST $A/feed/append -H 'content-type: application/json' --data-binary @/tmp/dte_feed.json | head -c 200
echo
GOT=0
for i in $(seq 1 20); do
  [ "$(fcount $B)" != "0" ] && { GOT=$i; break; }
  sleep 3
done
[ "$GOT" != "0" ] && ok "oversized feed event reached B without catch-up (t+$((GOT * 3))s)" \
  || bad "oversized feed event NEVER arrived within 60s — directed feed push not working"
fi

# ---------------------------------------------------------------- grup
if run grup; then
echo
echo "== GRUP: one writer, $((NPEER - 1)) receivers, one topic =="
GSTAMP=$(date +%s)
G=$(python3 -c "import hashlib;print(hashlib.sha256(b'grup-$GSTAMP').hexdigest())")
for i in $(seq 0 $((NPEER - 1))); do
  MEM=$(python3 -c "
import json,sys
ids='''${EIDS[*]}'''.split()
print(json.dumps([x for j,x in enumerate(ids) if j!=$i]))")
  curl -s -XPOST "${URLS[$i]}/docs" -H 'content-type: application/json' \
    -d "{\"topic\":\"$G\",\"members\":$MEM}" >/dev/null
done
sleep 25

# One fan-out round -> "k/total seconds-to-last"
fanout() {  # $1 = value size
  local S=$1 i base k=0 last=0 now
  local BASE=()
  for i in $(seq 1 $((NPEER - 1))); do BASE+=("$(recv_of "${URLS[$i]}")"); done
  python3 "$PYPUT" "$G" "g$S" "$S" > /tmp/dte_put.json
  curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
    --data-binary @/tmp/dte_put.json >/dev/null
  local seen=""; local t
  for t in $(seq 1 30); do
    k=0
    for i in $(seq 1 $((NPEER - 1))); do
      now=$(recv_of "${URLS[$i]}")
      [ "${now:-0}" -gt "${BASE[$((i - 1))]:-0}" ] 2>/dev/null && k=$((k + 1))
    done
    last=$t
    [ $k -ge $((NPEER - 1)) ] && break
    sleep 1
  done
  echo "$k/$((NPEER - 1)) ${last}s"
}

R1=$(fanout 512)
echo "  · payload 512B (below threshold): $R1"
[ "${R1%%/*}" = "$((NPEER - 1))" ] && ok "full fan-out to all receivers ($R1)" \
  || bad "fan-out incomplete ($R1)"

# ABOVE the threshold: run last since it breaks connections and later results would be invalid.
R2=$(fanout 8192)
echo "  · payload 8KB (above threshold) via gossip: $R2"
# The recv delta above does not decide pass/fail; only whether the CONTENT arrives (pull after poke,
# or directed push) does.
KE=0
for t in $(seq 1 20); do
  KE=0
  for i in $(seq 1 $((NPEER - 1))); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$G" | q 'sum(1 for k in d.get("entries",{}) if k=="g8192")')" = "1" ] \
      && KE=$((KE + 1))
  done
  [ $KE -ge $((NPEER - 1)) ] && break
  sleep 3
done
[ "$KE" = "$((NPEER - 1))" ] && ok "8KB payload content still reached $KE/$((NPEER - 1)) receivers (directed push)" \
  || bad "8KB payload content reached only $KE/$((NPEER - 1)) receivers"
fi

# ---------------------------------------------------------------- sentinel
if run sentinel; then
echo
echo "== SENTINEL: oversized payload propagates across the whole $NPEER-peer CHAIN =="
# CHAIN, not mesh: peer i only has members=[peer i-1], so the last peer has no direct dial path to
# the writer; arrival means the poke propagated and each receiver pulled on its own.
SSTAMP=$(date +%s)
ST=$(python3 -c "import hashlib;print(hashlib.sha256(b'sentinel-$SSTAMP').hexdigest())")
LAST=$((NPEER - 1))
for i in $(seq 0 $LAST); do
  if [ $i -eq 0 ]; then MEM="[]"; else MEM="[\"${EIDS[$((i - 1))]}\"]"; fi
  curl -s -XPOST "${URLS[$i]}/docs" -H 'content-type: application/json' \
    -d "{\"topic\":\"$ST\",\"members\":$MEM}" >/dev/null
done
sleep 25

# EPHEMERAL control channel with a tiny payload — never docs/put, which fattens its own probe topic.
SCTRL=$(python3 -c "import hashlib;print(hashlib.sha256(b'sctrl-$SSTAMP').hexdigest())")
for i in 0 $LAST; do
  curl -s -XPOST "${URLS[$i]}/topics/subscribe" -H 'content-type: application/json' \
    -d "{\"topic\":\"$SCTRL\",\"members\":[\"${EIDS[0]}\",\"${EIDS[$LAST]}\"]}" >/dev/null
done
sleep 8
sctrl_hidup() {
  local base after
  base=$(recv_of "${URLS[$LAST]}")
  curl -s -XPOST "${URLS[0]}/topics/publish" -H 'content-type: application/json' \
    -d "{\"topic\":\"$SCTRL\",\"payload\":\"aGFsbw==\"}" >/dev/null
  sleep 4
  after=$(recv_of "${URLS[$LAST]}")
  [ "${after:-0}" -gt "${base:-0}" ] 2>/dev/null
}

BASE_RECV=(); for i in $(seq 1 $LAST); do BASE_RECV+=("$(recv_of "${URLS[$i]}")"); done
python3 "$PYPUT" "$ST" "besar" 8000 > /tmp/dte_sent.json   # RANDOM hex, not repeated letters
curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
  --data-binary @/tmp/dte_sent.json >/dev/null

# ASSERTION 1: propagation reaches the END of the chain.
KE=0
for t in $(seq 1 20); do
  KE=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$ST" | q 'sum(1 for k in d.get("entries",{}) if k=="besar")')" = "1" ] \
      && KE=$((KE + 1))
  done
  [ $KE -ge $LAST ] && break
  sleep 3
done
[ "$KE" = "$LAST" ] && ok "oversized payload reached $KE/$LAST receivers INCLUDING the chain end" \
  || bad "reached only $KE/$LAST receivers — poke propagation did not cross the chain"
UJUNG=$(curl -s "${URLS[$LAST]}/docs/entries?topic=$ST" | q 'sum(1 for k in d.get("entries",{}) if k=="besar")')
[ "$UJUNG" = "1" ] && ok "end peer (no direct dial path to the writer) received it" \
  || bad "end peer did not receive it (=$UJUNG)"

# ASSERTION 2: the channel really is gossip (an old binary never broadcasts it, so recv delta stays 0).
NAIK=0
for i in $(seq 1 $LAST); do
  now=$(recv_of "${URLS[$i]}")
  [ "${now:-0}" -gt "${BASE_RECV[$((i - 1))]:-0}" ] 2>/dev/null && NAIK=$((NAIK + 1))
done
[ "$NAIK" -gt 0 ] && ok "gossip bytes actually flowed during the oversized write ($NAIK/$LAST receivers)" \
  || bad "zero gossip bytes — no poke was broadcast"

# ASSERTION 3: control channel survives; a poke must not cut connections like a large payload does.
if sctrl_hidup; then ok "ephemeral control channel SURVIVED (poke fits in a frame)"
else bad "control channel DEAD — poke/payload cut gossip"; fi

# ASSERTION 4: bounded amplification; five back-to-back writes must not cause 5×(N-1) dials to the writer.
DBASE=$($DK logs "lvpeer-${LETTERS[0]}" 2>&1 | grep -ac "merge-sync" || true)
for n in 1 2 3 4 5; do
  python3 "$PYPUT" "$ST" "b$n" 8000 > /tmp/dte_sent.json
  curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
    --data-binary @/tmp/dte_sent.json >/dev/null
  sleep 0.5
done
sleep 25
DAFTER=$($DK logs "lvpeer-${LETTERS[0]}" 2>&1 | grep -ac "merge-sync" || true)
DELTA=$((DAFTER - DBASE))
BATAS=$((2 * LAST * 5))
[ "$DELTA" -le "$BATAS" ] && ok "amplification bounded (merge-sync connections at the writer +$DELTA ≤ $BATAS)" \
  || bad "amplification out of control (+$DELTA > $BATAS)"

# ASSERTION 4b: the amplification number alone is not enough; the LAST write before silence (b5) must
# reach everyone, exercising both the writer-side brake and the receiver debounce.
KB=0
for t in $(seq 1 25); do
  KB=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$ST" | q 'sum(1 for k in d.get("entries",{}) if k=="b5")')" = "1" ] \
      && KB=$((KB + 1))
  done
  [ $KB -ge $LAST ] && break
  sleep 3
done
[ "$KB" = "$LAST" ] && ok "LAST write before silence (b5) reached $KB/$LAST receivers" \
  || bad "b5 reached only $KB/$LAST — pokes swallowed by brake/debounce were not rescheduled"

# ASSERTION 5: no leak; the poke must not surface as an app payload nor be forgeable by apps.
SSE6=/tmp/dte_sent_sse.log; : > $SSE6
curl -sN --max-time 25 "${URLS[$LAST]}/events" > $SSE6 & SP=$!
sleep 3
python3 "$PYPUT" "$ST" "bocor" 8000 > /tmp/dte_sent.json
curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' --data-binary @/tmp/dte_sent.json >/dev/null
sleep 20; { kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
grep -q "DLSENT1" $SSE6 && bad "poke LEAKED to /events as an app payload" \
  || ok "poke never appeared on /events"
PALSU=$(curl -s -XPOST "${URLS[0]}/topics/publish" -H 'content-type: application/json' \
  -d "{\"topic\":\"$SCTRL\",\"payload\":\"RExTRU5UMQo=\"}" | q 'd.get("ok", d.get("error",""))')
[ "$PALSU" != "True" ] && ok "app cannot forge a poke via /topics/publish" \
  || bad "sentinel-marked payload was accepted as-is"

# ASSERTION 6: the feed path propagates too (not only docs).
SFEED=$(python3 -c "import hashlib;print(hashlib.sha256(b'sfeed-$SSTAMP').hexdigest())")
for i in $(seq 0 $LAST); do
  if [ $i -eq 0 ]; then MEM="[]"; else MEM="[\"${EIDS[$((i - 1))]}\"]"; fi
  curl -s -XPOST "${URLS[$i]}/feed/subscribe" -H 'content-type: application/json' \
    -d "{\"feed_id\":\"$SFEED\",\"members\":$MEM}" >/dev/null
done
sleep 20
python3 -c "
import base64,json,os,sys
sys.stdout.write(json.dumps({'feed_id':'$SFEED','app':'uji','payload':base64.b64encode(os.urandom(6000)).decode()}))" \
  > /tmp/dte_sfeed.json
curl -s -XPOST "${URLS[0]}/feed/append" -H 'content-type: application/json' --data-binary @/tmp/dte_sfeed.json >/dev/null
KF=0
for t in $(seq 1 20); do
  KF=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/feed/inventory?feed_id=$SFEED" | q 'len(d.get("inventory", d.get("events", [])))')" != "0" ] \
      && KF=$((KF + 1))
  done
  [ $KF -ge $LAST ] && break
  sleep 3
done
[ "$KF" = "$LAST" ] && ok "oversized feed event propagated to $KF/$LAST receivers" \
  || bad "feed event reached only $KF/$LAST receivers"
fi

# ---------------------------------------------------------------- sentinel-tunda
if run sentinel-tunda; then
echo
echo "== SENTINEL-TUNDA: a FAILED pull is rescheduled, then redirected to another peer =="
# Tests what happens when the pull after a poke FAILS (not propagation; that is `sentinel`). Plumtree
# duplicates vanish within milliseconds and no periodic tick patches the last write, so a retry chain
# is required. `docker pause` is used, not `stop`: pause makes the dial hang until timeout like a failed
# NAT/hole-punch, while stop refuses instantly (a different error path).
TSTAMP=$(date +%s)
TT=$(python3 -c "import hashlib;print(hashlib.sha256(b'stunda-$TSTAMP').hexdigest())")
LAST=$((NPEER - 1))
W="lvpeer-${LETTERS[0]}"
for i in $(seq 0 $LAST); do
  if [ $i -eq 0 ]; then MEM="[]"; else MEM="[\"${EIDS[$((i - 1))]}\"]"; fi
  curl -s -XPOST "${URLS[$i]}/docs" -H 'content-type: application/json' \
    -d "{\"topic\":\"$TT\",\"members\":$MEM}" >/dev/null
done
sleep 25

# Evidence of the MECHANISM, not the outcome: NeighborUp catch-up can also deliver the payload, so only
# a pull-success log line with attempt number > 0 proves the retry chain (an old binary never prints it).
# ANSI color codes must be stripped first: tracing writes `percobaan\e[0m\e[2m=\e[0m2`.
peer_dgn_percobaan() {  # $1 = attempt-number regex -> how many peers logged it
  local i n=0
  for i in $(seq 0 $LAST); do
    $DK logs "lvpeer-${LETTERS[$i]}" 2>&1 \
      | sed $'s/\033\[[0-9;]*m//g' \
      | grep -a "payload pulled after sentinel poke" \
      | grep -qaE "percobaan=$1" && n=$((n + 1))
  done
  echo $n
}

hitung_kunci() {  # $1=key -> how many receivers (1..LAST) already have it
  local i n=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$TT" | q 'sum(1 for k in d.get("entries",{}) if k=="'"$1"'")')" = "1" ] \
      && n=$((n + 1))
  done
  echo $n
}

# --- Part 1: writer vanishes right after writing, returns mid-backoff.
# Timing is critical: pull jitter is only 0-1.5s (`PULL_JITTER_MS`) and one remote `docker pause` takes
# 0.3-0.9s, so warm the docker connection, pause CONCURRENTLY with the put, and check the freeze really
# caught some receivers; otherwise report UNTESTED, not pass.
$DK ps -q >/dev/null 2>&1   # warm the connection; the first pause is always slowest
python3 "$PYPUT" "$TT" "tunda1" 8000 > /tmp/dte_tunda.json
( $DK pause "$W" >/dev/null 2>&1 ) &
PAUSER=$!
curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
  --data-binary @/tmp/dte_tunda.json >/dev/null
wait $PAUSER
A0=$(hitung_kunci tunda1)
echo "  writer frozen; content had reached $A0/$LAST at that point"
sleep 24          # attempt 1 (15s) + backoff 2s + attempt 2 (5s) have passed
$DK unpause "$W" >/dev/null 2>&1 && echo "  writer thawed — next attempt must succeed"

K1=$A0
for t in $(seq 1 30); do
  K1=$(hitung_kunci tunda1)
  [ "$K1" -ge "$LAST" ] && break
  sleep 4
done
ULANG1=$(peer_dgn_percobaan '[1-9]')
if [ "$A0" -ge "$LAST" ] 2>/dev/null; then
  echo "  ⚠ freeze lost the race to the pull — this part is UNTESTED (retry, or raise GRUP_N)"
else
  [ "$ULANG1" -gt 0 ] \
    && ok "failed pull was RESCHEDULED — $ULANG1 peers succeeded on attempt 2/3 (content: $A0 → $K1 of $LAST)" \
    || bad "zero peers succeeded on a retry — failed pull was never retried (content: $A0 → $K1 of $LAST)"
fi

# --- Part 2: writer NEVER returns. Content only arrives if the last attempt is redirected to ANOTHER
# peer already holding it; the 12s pause lets nearby peers pull first. Uses a NEW topic: after part 1
# the writer's `topic_members` covers the whole swarm, so the directed push would reach everyone.
TT2=$(python3 -c "import hashlib;print(hashlib.sha256(b'stunda2-$TSTAMP').hexdigest())")
for i in $(seq 0 $LAST); do
  if [ $i -eq 0 ]; then MEM="[]"; else MEM="[\"${EIDS[$((i - 1))]}\"]"; fi
  curl -s -XPOST "${URLS[$i]}/docs" -H 'content-type: application/json' \
    -d "{\"topic\":\"$TT2\",\"members\":$MEM}" >/dev/null
done
sleep 25
hitung_kunci2() {
  local i n=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$TT2" | q 'sum(1 for k in d.get("entries",{}) if k=="'"$1"'")')" = "1" ] \
      && n=$((n + 1))
  done
  echo $n
}
# `percobaan=` counts are read from logs since container start (part 1 may have filled them): take a
# baseline and require an INCREASE.
ALIH_BASE=$(peer_dgn_percobaan '3')
python3 "$PYPUT" "$TT2" "tunda2" 8000 > /tmp/dte_tunda.json
( $DK pause "$W" >/dev/null 2>&1 ) &
PAUSER=$!
curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
  --data-binary @/tmp/dte_tunda.json >/dev/null
wait $PAUSER
# Concurrent freeze (as in part 1); we need a HALF-DONE freeze: some peers hold the payload (redirect
# sources) and some do not. If A=0 or A=LAST nothing is tested and it says so.
AWAL2=$(hitung_kunci2 tunda2)
echo "  writer frozen permanently (content had reached $AWAL2/$LAST)"
K2=$AWAL2
for t in $(seq 1 40); do
  K2=$(hitung_kunci2 tunda2)
  [ "$K2" -ge "$LAST" ] && break
  sleep 4
done
$DK unpause "$W" >/dev/null 2>&1
# As in part 1, read the attempt number: `percobaan=3` (the 4th attempt) is the redirect to another
# peer and no other kernel path prints it.
ALIH=$(peer_dgn_percobaan '3')
if [ "$AWAL2" -ge "$LAST" ] 2>/dev/null || [ "$AWAL2" -eq 0 ] 2>/dev/null; then
  echo "  ⚠ freeze was not half-done (A=$AWAL2 of $LAST) — other-peer assertion UNTESTED, retry"
else
  [ "$ALIH" -gt "$ALIH_BASE" ] \
    && ok "last attempt redirected to another peer — peers at attempt 4: $ALIH_BASE → $ALIH (content: $AWAL2 → $K2 of $LAST)" \
    || bad "no increase in attempt-4 peers ($ALIH_BASE → $ALIH) — redirect not working (content: $AWAL2 → $K2 of $LAST)"
fi

# --- Negative control: the retry chain must not starve other dial paths; a tiny EPHEMERAL channel stays alive.
TCTRL=$(python3 -c "import hashlib;print(hashlib.sha256(b'tctrl-$TSTAMP').hexdigest())")
for i in 0 $LAST; do
  curl -s -XPOST "${URLS[$i]}/topics/subscribe" -H 'content-type: application/json' \
    -d "{\"topic\":\"$TCTRL\",\"members\":[\"${EIDS[0]}\",\"${EIDS[$LAST]}\"]}" >/dev/null
done
sleep 10
TBASE=$(recv_of "${URLS[$LAST]}")
curl -s -XPOST "${URLS[0]}/topics/publish" -H 'content-type: application/json' \
  -d "{\"topic\":\"$TCTRL\",\"payload\":\"aGFsbw==\"}" >/dev/null
sleep 5
TAFTER=$(recv_of "${URLS[$LAST]}")
[ "${TAFTER:-0}" -gt "${TBASE:-0}" ] 2>/dev/null \
  && ok "control channel stayed alive — retry chain does not starve other paths" \
  || bad "control channel DEAD after the retry chain — dial budget starved"
fi

# ---------------------------------------------------------------- sentinel-campur
if run sentinel-campur; then
echo
echo "== SENTINEL-CAMPUR: two kernel versions in ONE swarm =="
# Does an old peer still RELAY a poke it does not understand? iroh-gossip forwards bytes below the app
# layer, so in theory yes; the chain puts the old peers in the MIDDLE so the answer cannot be masked.
# Prerequisite (once): build the p2pd:pre-sentinel image (see header) and run with PEER_LAMA="3 5".
CSTAMP=$(date +%s)
CT=$(python3 -c "import hashlib;print(hashlib.sha256(b'scampur-$CSTAMP').hexdigest())")
LAST=$((NPEER - 1))
# Old peers also get the writer as a member: the writer only knows peers that OPEN a merge-sync
# connection to it, so in a pure chain the directed push has no route to them and the assertion becomes
# a coin flip. Known limit, not hidden: an old peer unknown to the writer is not guaranteed the payload.
for i in $(seq 0 $LAST); do
  if [ $i -eq 0 ]; then
    MEM="[]"
  else
    MEM="[\"${EIDS[$((i - 1))]}\"]"
    for l in $PEER_LAMA; do
      [ "$l" = "$i" ] && MEM="[\"${EIDS[$((i - 1))]}\",\"${EIDS[0]}\"]"
    done
  fi
  curl -s -XPOST "${URLS[$i]}/docs" -H 'content-type: application/json' \
    -d "{\"topic\":\"$CT\",\"members\":$MEM}" >/dev/null
done
sleep 25

python3 "$PYPUT" "$CT" "campur" 8000 > /tmp/dte_campur.json
curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
  --data-binary @/tmp/dte_campur.json >/dev/null

KC=0
for t in $(seq 1 25); do
  KC=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$CT" | q 'sum(1 for k in d.get("entries",{}) if k=="campur")')" = "1" ] \
      && KC=$((KC + 1))
  done
  [ $KC -ge $LAST ] && break
  sleep 3
done
[ "$KC" = "$LAST" ] && ok "content reached $KC/$LAST receivers despite the mixed-version chain" \
  || bad "only $KC/$LAST — old-version peer broke the propagation chain"

# The peer DOWNSTREAM of an old peer is the crux: it only receives if the old peer forwards the poke.
HILIR=$LAST
[ "$(curl -s "${URLS[$HILIR]}/docs/entries?topic=$CT" | q 'sum(1 for k in d.get("entries",{}) if k=="campur")')" = "1" ] \
  && ok "peer downstream of the old peer received it — poke still relayed by the plumtree layer" \
  || bad "downstream peer did not receive it — old peer swallowed the poke instead of relaying it"

# Old peers themselves still get the content via the retained directed push, which only works because
# the writer was made to know them above.
for i in $PEER_LAMA; do
  [ "$i" -le "$LAST" ] || continue
  [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$CT" | q 'sum(1 for k in d.get("entries",{}) if k=="campur")')" = "1" ] \
    && ok "old peer #$i still received the content (old directed push still works)" \
    || bad "old peer #$i did not receive the content"
done

# Nothing may DIE: a poke nobody understands must land as `warn!`, not a panic or dropped connection.
SEHAT=0; PANIK=0
for i in $(seq 0 $LAST); do
  [ "$(curl -s --max-time 5 "${URLS[$i]}/healthz")" = "ok" ] && SEHAT=$((SEHAT + 1))
  n=$($DK logs "lvpeer-${LETTERS[$i]}" 2>&1 | grep -ac "panicked" || true)
  PANIK=$((PANIK + n))
done
[ "$SEHAT" = "$NPEER" ] && ok "$SEHAT/$NPEER daemons still healthy after the cross-version poke" \
  || bad "only $SEHAT/$NPEER daemons healthy"
[ "$PANIK" = "0" ] && ok "zero panics in both versions" || bad "$PANIK panics recorded"
fi

# ---------------------------------------------------------------- restart-doc
if run restart-doc; then
echo
echo "== RESTART-DOC: how long until live MergeDoc recovers after a peer restarts? =="
# Doc state (`node.topics`, `node.docs`, `topic_keys`, `online_peers`) is lost at boot (boot.rs), and the
# proactive `join_doc` catch-up only greets peers in `online_peers`, which is empty at boot.
RSTAMP=$(date +%s)
RT=$(python3 -c "import hashlib;print(hashlib.sha256(b'restart-$RSTAMP').hexdigest())")

# Bidirectional contacts first: `resubscribe_missing_topics` bootstraps from known_contact_ids().
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
sleep 8

setkey() { curl -s -XPOST "$1/docs/key" -H 'content-type: application/json' \
  -d "{\"topic\":\"$RT\",\"peer\":\"$2\"}" >/dev/null; }
curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$RT\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$RT\",\"members\":[\"$AID\"]}" >/dev/null
setkey $A "$BID"; setkey $B "$AID"
sleep 12

BASE0=$(probe_put $A $CA $B "$RT" "pra" 32 20)
[ "$(echo "$BASE0" | cut -d' ' -f1)" != "0" ] && ok "baseline: A→B live before restart" \
  || { bad "baseline failed — whole restart-doc section INVALID"; }

$DK restart $CB >/dev/null 2>&1
for i in $(seq 1 90); do [ "$(curl -s --max-time 3 $B/healthz)" = "ok" ] && break; sleep 1; done
T0=$(date +%s)
echo "  · B answered /healthz after ${i}s"
# topic_keys is NOT persisted (boot.rs): without re-setting it incoming values stay ciphertext.
setkey $B "$AID"

# Measure A→B: the restarted side lost its subscriptions, so the two directions are not symmetric.
arah() {  # $1=writer url $2=writer container $3=measurer url $4=label
  local i r delta t_live=0 t_entry=0 el
  for i in $(seq 1 24); do
    r=$(probe_put "$1" "$2" "$3" "$RT" "p$4$i" 32 12)
    delta=$(echo "$r" | cut -d' ' -f1); el=$(( $(date +%s) - T0 ))
    [ "$t_entry" = "0" ] && [ "$(echo "$r" | cut -d' ' -f3)" = "1" ] && t_entry=$el
    if [ "$delta" != "0" ]; then t_live=$el; break; fi
    sleep 3
  done
  echo "$t_live $t_entry"
}
AB=$(arah $A $CA $B "ab")
TL=$(echo "$AB" | cut -d' ' -f1); TE=$(echo "$AB" | cut -d' ' -f2)
echo "  · A→B  T_live=${TL}s  T_entry=${TE}s  (T_topics=$(curl -s $B/topics | q 'sum(1 for t in d.get("topics",[]) if t["topic"]=="'$RT'")') hadir, presence=$(curl -s $B/presence/online | q 'len(d.get("peers",d.get("online",[])))'))"
if [ "$TL" = "0" ]; then bad "A→B never became live again within ~5 minutes"
elif [ "$TL" -le 60 ]; then ok "A→B live recovered in ${TL}s (≤60s)"
else bad "A→B live recovered only after ${TL}s — not boot recovery but the 5-minute gossip-health tick"; fi

BA=$(arah $B $CB $A "ba")
TL2=$(echo "$BA" | cut -d' ' -f1)
echo "  · B→A  T_live=${TL2}s"
if [ "$TL2" = "0" ]; then bad "B→A never became live again"
elif [ "$TL2" -le 60 ]; then ok "B→A live recovered in ${TL2}s (≤60s)"
else bad "B→A live recovered only after ${TL2}s"; fi
fi

# ---------------------------------------------------------------- mailbox
if run mailbox; then
echo
echo "== MAILBOX: 1:1 deposit to a dead peer, delivered when it comes back =="
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
K=""
for i in $(seq 1 15); do
  K=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["enc_pubkey"] for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), "")')
  [ -n "$K" ] && [ "$K" != "None" ] && break; sleep 4
done
[ -n "$K" ] && [ "$K" != "None" ] && ok "B enc_pubkey resolved at A (send precondition)" \
  || bad "B enc_pubkey never resolved"

$DK stop $CB >/dev/null 2>&1; sleep 3
OID="off-$(date +%s)"
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$OID\",\"payload\":\"{}\"}" >/dev/null
sleep 5
P=$(curl -s $A/mailbox/status | q 'd.get("pending", d.get("count", -1))')
[ "$P" != "0" ] && [ "$P" != "-1" ] && ok "deposit stored in A's outbox (pending=$P)" || bad "outbox empty (=$P)"

SSE3=/tmp/dte_mb.log; : > $SSE3
# Attach the listener BEFORE B starts (retry each second until HTTP answers); otherwise the event can
# pass before anyone listens.
listen_b() { for i in $(seq 1 60); do curl -sN --max-time 130 $B/events >> $SSE3 && return; sleep 1; done; }
listen_b & SP=$!
$DK start $CB >/dev/null 2>&1
for i in $(seq 1 130); do grep -q "$OID" $SSE3 && break; sleep 1; done
{ kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
# SSE stays informational: the ALPN router starts BEFORE the HTTP listener (boot.rs) and SSE has no replay.
grep -q "$OID" $SSE3 && echo "  · deposit visible on SSE too" \
  || echo "  · deposit landed before any SSE subscriber (expected — the durable inbox caught it)"
# Hard assertion: the deposit MUST land durably in the recipient inbox (no p2p:listen acks here).
# A pre-inbox binary returns 404 for this route -> red.
IB=$(curl -s "$B/mailbox/inbox?app=dchat" | q 'any(i["id"]=="'$OID'" for i in d.get("items",[]))')
[ "$IB" = "True" ] && ok "deposit landed DURABLY in the recipient inbox (independent of SSE)" \
  || bad "deposit missing from the recipient inbox (=$IB)"
# Real assertion: sender outbox and proxy empty only after the recipient acks. Polled because outbox
# cleanup runs on the 60s maintenance tick.
OA=-1; OC=-1
for i in $(seq 1 18); do
  OA=$(curl -s $A/mailbox/status | q 'd.get("count",-1)')
  OC=$(curl -s $C/mailbox/status | q 'd.get("count",-1)')
  [ "$OA" = "0" ] && [ "$OC" = "0" ] && break
  sleep 10
done
[ "$OA" = "0" ] && [ "$OC" = "0" ] && ok "sender and proxy outboxes empty (ack proof, not timing proof)" \
  || bad "deposit still stuck (A=$OA C=$OC)"
fi

# ---------------------------------------------------------------- inbox
if run inbox; then
echo
echo "== INBOX: deposit that lands with NO SSE subscriber at all =="
# SSE is a memoryless broadcast bus: a message landing with no subscriber went to zero listeners while
# SeenSet marked it seen and the sender got ok:true. This section never opens `/events`.
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
K=""
for i in $(seq 1 15); do
  K=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["enc_pubkey"] for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), "")')
  [ -n "$K" ] && [ "$K" != "None" ] && break; sleep 4
done
[ -n "$K" ] && [ "$K" != "None" ] || bad "B enc_pubkey did not resolve — rest of INBOX invalid"

NID="ibx-$(date +%s)"
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dmarket\",\"type\":\"order\",\"id\":\"$NID\",\"payload\":\"{\\\"n\\\":1}\"}" >/dev/null
for i in $(seq 1 30); do
  HIT=$(curl -s "$B/mailbox/inbox?app=dmarket" | q 'any(i["id"]=="'$NID'" for i in d.get("items",[]))')
  [ "$HIT" = "True" ] && break; sleep 2
done
[ "$HIT" = "True" ] && ok "deposit held in the inbox with ZERO SSE subscribers ever" \
  || bad "deposit lost without an SSE subscriber (=$HIT)"

# Payload intact: the inbox stores plaintext, not an envelope that still needs decrypting.
PL=$(curl -s "$B/mailbox/inbox?app=dmarket" | q 'next((i["payload"] for i in d.get("items",[]) if i["id"]=="'$NID'"), "")')
[ "$PL" = '{"n":1}' ] && ok "payload intact in inbox ($PL)" || bad "payload corrupt/empty (=$PL)"

# The app filter must really filter, or per-app draining replays other apps' messages.
OTHER=$(curl -s "$B/mailbox/inbox?app=app-yang-tak-ada" | q 'len(d.get("items",[]))')
[ "$OTHER" = "0" ] && ok "?app= filter filters" || bad "app filter leaks (=$OTHER)"

curl -s -XPOST $B/mailbox/ack -H 'content-type: application/json' \
  -d "{\"items\":[{\"app\":\"dmarket\",\"id\":\"$NID\"}]}" >/dev/null
GONE=$(curl -s "$B/mailbox/inbox?app=dmarket" | q 'any(i["id"]=="'$NID'" for i in d.get("items",[]))')
[ "$GONE" = "False" ] && ok "ack removes the entry from the inbox" || bad "entry still present after ack (=$GONE)"

# Ack is not a back door: (app,id) dedupe still holds, so a resend must not revive an acked entry.
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dmarket\",\"type\":\"order\",\"id\":\"$NID\",\"payload\":\"{\\\"n\\\":2}\"}" >/dev/null
sleep 8
BACK=$(curl -s "$B/mailbox/inbox?app=dmarket" | q 'any(i["id"]=="'$NID'" for i in d.get("items",[]))')
[ "$BACK" = "False" ] && ok "resend after ack still rejected by dedupe (ack is not a replay door)" \
  || bad "acked entry came back to life (=$BACK)"

# Negative control: if this is zero in ALL cases the assertions above test nothing.
NEG=$(curl -s "$B/mailbox/status" | q 'd.get("inbox_pending",-1)')
[ "$NEG" != "-1" ] && ok "status reports inbox_pending (=$NEG)" || bad "status does not know inbox_pending"

# The LARGEST advertised payload (`MAX_PAYLOAD_BYTES` 400KB) must actually land. Ciphertext serializes as
# a JSON number array (~4 wire bytes per byte), the receiver closes silently, and nothing shows on the
# receiver side, so the assertion must be on the receiver.
BID_BIG="big-$(date +%s)"
python3 -c "
import json,sys
sys.stdout.write(json.dumps({'recipient':'$BID','app':'besar','type':'x','id':'$BID_BIG',
  'payload':'q'*409600}))" > /tmp/dte_big.json
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' --data-binary @/tmp/dte_big.json >/dev/null
BIGHIT=""
for i in $(seq 1 30); do
  BIGHIT=$(curl -s "$B/mailbox/inbox?app=besar" | q 'any(i["id"]=="'$BID_BIG'" for i in d.get("items",[]))')
  [ "$BIGHIT" = "True" ] && break; sleep 2
done
[ "$BIGHIT" = "True" ] && ok "400KB payload (advertised limit) actually landed" \
  || bad "400KB payload never landed (=$BIGHIT)"
BIGLEN=$(curl -s "$B/mailbox/inbox?app=besar" | q 'next((len(i["payload"]) for i in d.get("items",[]) if i["id"]=="'$BID_BIG'"), 0)')
[ "$BIGLEN" = "409600" ] && ok "payload intact at 409600 bytes" || bad "payload not intact (=$BIGLEN)"

# Per-sender quota: one peer must not fill another's inbox, and landed entries must not be evicted.
# Valid ONLY with the cap lowered via env (everything stops at 400KB anyway):
#   P2P_MAILBOX_INBOX_PER_SENDER_BYTES=200000 bash ... --only=inbox
if [ -n "${P2P_MAILBOX_INBOX_PER_SENDER_BYTES:-}" ]; then
  MID=$(python3 -c 'print("z"*50000)')
  for n in $(seq 1 8); do
    curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
      -d "{\"recipient\":\"$BID\",\"app\":\"flood\",\"type\":\"x\",\"id\":\"f-$n\",\"payload\":\"$MID\"}" >/dev/null
    sleep 1
  done
  sleep 10
  FN=$(curl -s "$B/mailbox/inbox?app=flood&limit=500" | q 'len(d.get("items",[]))')
  [ -n "$FN" ] && [ "$FN" -gt 0 ] && [ "$FN" -lt 8 ] \
    && ok "per-sender quota binds: some landed, the rest REJECTED (landed $FN of 8)" \
    || bad "per-sender quota does not bind / nothing landed (=$FN)"
  # Landed entries must not be evicted by the flood: the quota REJECTS rather than evicts, otherwise
  # anyone could discard others' valid orders by sending junk.
  ST=$(curl -s "$B/mailbox/inbox?app=dmarket" | q 'len(d.get("items",[]))')
  [ "$ST" = "0" ] && ok "old entries intact after the flood (this one was already acked)" \
    || bad "unexpected dmarket inbox state (=$ST)"
else
  echo "  · skipping per-sender quota test (set P2P_MAILBOX_INBOX_PER_SENDER_BYTES to run it)"
fi
fi

# ---------------------------------------------------------------- tahan
if run tahan; then
echo
echo "== TAHAN: dead sender, dedupe, malformed payload =="
$DK stop $CB >/dev/null 2>&1; sleep 2
RID="rst-$(date +%s)"
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$RID\",\"payload\":\"{}\"}" >/dev/null
sleep 4
$DK restart $CA >/dev/null 2>&1; sleep 12    # the SENDER is the one killed
P=$(curl -s $A/mailbox/status | q 'd.get("pending", d.get("count", -1))')
[ "$P" != "0" ] && [ "$P" != "-1" ] && ok "outbox survived a SENDER restart (pending=$P)" || bad "outbox lost (=$P)"
SSE4=/tmp/dte_rs.log; : > $SSE4
# As in mailbox: attach the listener first, then start B.
listen_b4() { for i in $(seq 1 60); do curl -sN --max-time 130 $B/events >> $SSE4 && return; sleep 1; done; }
listen_b4 & SP=$!
$DK start $CB >/dev/null 2>&1
for i in $(seq 1 130); do grep -q "$RID" $SSE4 && break; sleep 1; done
{ kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
grep -q "$RID" $SSE4 && ok "deposit still arrived although the sender had died" || bad "deposit lost"

SSE5=/tmp/dte_dup.log; : > $SSE5
curl -sN --max-time 60 $B/events > $SSE5 & SP=$!; sleep 3
DID="dup-$(date +%s)"
for n in 1 2 3; do
  curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
    -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$DID\",\"payload\":\"{\\\"n\\\":$n}\"}" >/dev/null
  sleep 2
done
sleep 20; { kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
# Not named `C`: that is the third peer URL; the clash once turned custody red with http=000.
DUPN=$(grep -c "$DID" $SSE5)
[ "$DUPN" = "1" ] && ok "3× send of same (app,id) → recipient saw it ONCE" || bad "dedupe leaks (=$DUPN)"

curl -s -XPOST $B/mailbox/send -H 'content-type: application/json' -d '{bukan json' >/dev/null 2>&1
curl -s -XPOST $B/docs/put -H 'content-type: application/json' -d '{"topic":"bukan-hex","key":"k","value":"v"}' >/dev/null 2>&1
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d '{"endpoint_id":"pendek"}' >/dev/null 2>&1
curl -s -XPOST $B/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$AID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"x\",\"payload\":\"$(python3 -c 'print("B"*500000)')\"}" >/dev/null 2>&1
sleep 3
[ "$(curl -s --max-time 8 $B/healthz)" = "ok" ] && ok "daemon alive after malformed/oversized requests" || bad "daemon B unhealthy"
[ "$(curl -s --max-time 8 $B/identity | q 'd["endpoint_id"]')" = "$BID" ] && ok "B identity intact (no silent restart)" || bad "B restarted/identity differs"
fi

# ---------------------------------------------------------------- ghost
if run ghost; then
echo
echo "== GHOST: liveness pruning across hosts =="
GH=$(python3 -c "import os;print(os.urandom(32).hex())")
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$GH\"}" >/dev/null
ST=""
for i in $(seq 1 14); do
  ST=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["stale"] for c in d["contacts"] if c["endpoint_id"]=="'$GH'"), "")')
  [ "$ST" = "True" ] && break; sleep 20
done
[ "$ST" = "True" ] && ok "ghost declared dead" || bad "ghost never declared (=$ST)"
[ "$(curl -s $A/crdt/contacts | q 'any(c["endpoint_id"]=="'$GH'" for c in d["contacts"])')" = "False" ] \
  && ok "ghost gone from the visible list" || bad "ghost still visible"
# Negative control: without it "the fix works" is indistinguishable from "everything is hidden".
BS=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["stale"] for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), "")')
BF=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["fail_streak"] for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), -1)')
[ "$BS" = "False" ] && [ "$BF" = "0" ] && ok "LIVE peer B stays visible (stale=False fail=0)" || bad "live peer tainted (stale=$BS fail=$BF)"
fi

# ---------------------------------------------------------------- custody
if run custody; then
echo
echo "== CUSTODY: bytes arrive even though the SENDER never comes online again =="
# Unlike `tahan` (sender only restarts and stays a byte source), here the sender is STOPPED and not
# restarted before the assertion is due.
for pair in "$A:$BID" "$A:$CID" "$B:$AID" "$B:$CID" "$C:$AID" "$C:$BID"; do
  curl -s -XPOST "${pair%%:*}/crdt/contacts" -H 'content-type: application/json' \
    -d "{\"endpoint_id\":\"${pair##*:}\"}" >/dev/null
done
K=""
for i in $(seq 1 15); do
  K=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["enc_pubkey"] for c in d["contacts"] if c["endpoint_id"]=="'$CID'"), "")')
  [ -n "$K" ] && [ "$K" != "None" ] && break; sleep 4
done
[ -n "$K" ] && [ "$K" != "None" ] && ok "C enc_pubkey resolved at A (deposit encryption precondition)" \
  || bad "C enc_pubkey did not resolve — deposit cannot be encrypted"

# ~2MB = multi-chunk (CHUNK 256KB) yet fast through the SSH tunnel; 64MB is tested manually.
F=$(mktemp); head -c 2097152 /dev/urandom > "$F"
SUM=$(shasum -a 256 "$F" | cut -d' ' -f1)

$DK stop $CC >/dev/null 2>&1; sleep 3
RESP=$(curl -s -XPOST "$A/blobs?peer=$CID&name=uji.bin&mime=application/octet-stream" \
  --data-binary @"$F" -H 'content-type: application/octet-stream')
QD=$(echo "$RESP" | q 'str(d.get("queued"))')
BID_BLOB=$(echo "$RESP" | q 'd.get("id","")')
[ "$QD" = "True" ] && [ "$BID_BLOB" = "$SUM" ] \
  && ok "send to C (dead) → queued + id = sha256 of file" || bad "send reply mismatch ($RESP)"

# Replication is spawned on the queued reply; allow time for 2MB encryption + three dials.
CNT=0
for i in $(seq 1 20); do
  CNT=$(curl -s $B/custody/status | q 'd.get("count",0)')
  [ "${CNT:-0}" != "0" ] && break; sleep 3
done
[ "${CNT:-0}" != "0" ] && ok "B holds the deposit (count=$CNT)" || bad "B received no deposit"
# The holder must NOT read the file: bytes in its store must be ciphertext. The path is /data (runtime_dir
# is the parent of `--identity`); a wrong path made this pass vacuously.
PLAIN=$($DK exec $CB sh -c "grep -c . /data/incoming/$SUM 2>/dev/null" 2>/dev/null)
[ -z "$PLAIN" ] && ok "B holds no plaintext (only ciphertext in custody/)" \
  || bad "B has a plaintext copy in incoming/ — custody encryption leaks"

$DK stop $CA >/dev/null 2>&1          # sender gone FOREVER
$DK start $CC >/dev/null 2>&1; sleep 12
GOT=""; CODE=""
for i in $(seq 1 40); do              # custody tick 90s → ≤2 ticks + slack
  CODE=$(curl -s --max-time 60 -o /tmp/dte_cust.bin -w '%{http_code}' "$C/blobs/$SUM")
  [ "$CODE" = "200" ] && { GOT=$(shasum -a 256 /tmp/dte_cust.bin | cut -d' ' -f1); break; }
  sleep 10
done
[ "$GOT" = "$SUM" ] && ok "bytes landed INTACT at C via the holder, sender still dead" \
  || bad "bytes did not arrive / corrupt (got=${GOT:-none} http=${CODE:-empty} attempt=$i)"
CT=$(curl -s -o /dev/null -w '%{content_type}' "$C/blobs/$SUM")
[ "$CT" = "application/octet-stream" ] && ok "content-type carried over (.mime written)" \
  || bad "content-type lost (=$CT) — images/video would render broken"

for i in $(seq 1 12); do
  CNT=$(curl -s $B/custody/status | q 'd.get("count",0)')
  [ "${CNT:-1}" = "0" ] && break; sleep 10
done
[ "${CNT:-1}" = "0" ] && ok "B dropped the deposit once delivery completed" || bad "deposit piles up at B (=$CNT)"
rm -f "$F"
$DK start $CA >/dev/null 2>&1
fi

# ---------------------------------------------------------------- kuota
if run kuota; then
echo
echo "== KUOTA: blob directory stops growing forever, without eating what is still referenced =="
# Measures DISK, not the channel, so it never touches `docs/put`. Run with a small quota and grace/TTL
# disabled so the quota+LRU path is what is tested (see header). `sed` strips ANSI escapes: tracing
# colors field names, so a literal match on "tick_secs=20" would miss.
POL=$($DK logs $CB 2>&1 | grep -a "blob quota policy" | tail -1 | sed 's/\x1b\[[0-9;]*m//g')
[ -n "$POL" ] && ok "blob policy readable in B's log (binary really is the new one)" \
  || bad "no 'blob quota policy' log line — most likely the OLD binary is running"
# Env that never reaches the container fails silently (tick stays 300s), so read it back from the log.
echo "$POL" | grep -q "tick_secs=${P2P_BLOB_TICK_SECS:-300}" \
  && ok "policy env actually reached the daemon (tick_secs=${P2P_BLOB_TICK_SECS:-300})" \
  || bad "env did not reach the container — results below invalid ($POL)"
CAP=$(curl -s $B/blobs/status | q 'd.get("cap",0)')
[ "${CAP:-0}" != "0" ] && echo "  · B cap = $CAP bytes" \
  || bad "/blobs/status gave no cap — feature missing in this binary"

for pair in "$A:$BID" "$B:$AID"; do
  curl -s -XPOST "${pair%%:*}/crdt/contacts" -H 'content-type: application/json' \
    -d "{\"endpoint_id\":\"${pair##*:}\"}" >/dev/null
done
sleep 5

# Six 2MB files → 12MB, well above the 6MB test quota; RANDOM content so each id differs (content-addressed).
IDS=()
KF=$(mktemp)
for i in $(seq 1 6); do
  head -c 2097152 /dev/urandom > "$KF"
  RID=$(curl -s -XPOST "$A/blobs?peer=$BID&name=k$i.bin&mime=application/octet-stream" \
    --data-binary @"$KF" -H 'content-type: application/octet-stream' | q 'd.get("id","")')
  IDS+=("$RID")
  sleep 1   # landing time gaps = a readable LRU order
done
rm -f "$KF"
[ "${#IDS[@]}" = "6" ] && [ -n "${IDS[0]}" ] && ok "six 2MB blobs landed at B" \
  || bad "blob send failed (ids=${IDS[*]})"

# Pin the SECOND one — positive control: older than the other four, so it would go first if pins were ignored.
PINRES=$(curl -s -XPUT "$B/blobs/${IDS[1]}/pin" -H 'content-type: application/json' -d '{"pinned":true}')
[ "$(echo "$PINRES" | q 'str(d.get("ok"))')" = "True" ] && ok "pin set at B" || bad "pin failed ($PINRES)"

echo "  · before sweep: $(curl -s $B/blobs/status | q '"count=%s bytes=%s pinned=%s" % (d.get("count"),d.get("bytes"),d.get("pinned"))')"

# Wait for housekeeping (default tick 300s; normally run with TICK 20s).
BYTES=0; CNT=0
for i in $(seq 1 40); do
  ST=$(curl -s $B/blobs/status)
  BYTES=$(echo "$ST" | q 'd.get("bytes",0)'); CNT=$(echo "$ST" | q 'd.get("count",0)')
  [ "${BYTES:-0}" -le "${CAP:-0}" ] 2>/dev/null && [ "${CNT:-0}" != "0" ] && break
  sleep 15
done
echo "  · after sweep: count=$CNT bytes=$BYTES cap=$CAP"
# TWO conditions: `count == 0` also satisfies `bytes <= cap`, a green that lies.
{ [ "${BYTES:-0}" -le "${CAP:-1}" ] && [ "${CNT:-0}" != "0" ]; } 2>/dev/null \
  && ok "B directory dropped below quota WITHOUT becoming empty" \
  || bad "quota not enforced or swept everything (count=$CNT bytes=$BYTES cap=$CAP)"

# Paired POSITIVE and NEGATIVE controls; without the negative one "nothing swept" passes green.
C2=$(curl -s -o /dev/null -w '%{http_code}' "$B/blobs/${IDS[1]}")
[ "$C2" = "200" ] && ok "PINNED blob survived although second oldest" || bad "pinned blob swept too (http=$C2)"
C1=$(curl -s -o /dev/null -w '%{http_code}' "$B/blobs/${IDS[0]}")
[ "$C1" = "404" ] && ok "oldest unpinned blob was swept" \
  || bad "nothing swept at all (oldest http=$C1) — quota only reported, not enforced"

# A holds LOCAL-origin copies of all six (12MB, twice the quota) and they must not be swept: A is the
# only pull source for recipients that have not pulled yet.
LA=$(curl -s -o /dev/null -w '%{http_code}' "$A/blobs/${IDS[0]}")
[ "$LA" = "200" ] && ok "local-origin copy at A immune although A exceeds quota" \
  || bad "sender local copy swept too (http=$LA) — recovery source lost"
echo "  · A: $(curl -s $A/blobs/status | q '"count=%s bytes=%s local_bytes=%s" % (d.get("count"),d.get("bytes"),d.get("local_bytes"))')"

# Sidecars must not be orphaned: `.mime` without a blob = wrong content-type / junk file.
NB=$($DK exec $CB sh -c 'ls /data/incoming 2>/dev/null | grep -c "^[0-9a-f]\{64\}$"')
NM=$($DK exec $CB sh -c 'ls /data/incoming 2>/dev/null | grep -c "\.mime$"')
[ "${NB:-0}" = "${NM:-1}" ] && ok "zero orphan .mime sidecars (blob=$NB mime=$NM)" \
  || bad "orphan sidecar left behind (blob=$NB mime=$NM)"

# The daemon must not restart silently, or "swept" could mean "fresh container with an empty directory".
[ "$(curl -s $B/healthz)" = "ok" ] && [ "$(curl -s $B/identity | q 'd["endpoint_id"]')" = "$BID" ] \
  && ok "B is still the same daemon (no silent restart)" || bad "B identity changed — results above invalid"
fi

echo
echo "== SUMMARY: $LULUS passed, $GAGAL failed =="
echo "Cleanup: $DK rm -f $CA $CB $CC && $DK network rm lvdiag"
exit $([ $GAGAL -eq 0 ] && echo 0 || echo 1)
