#!/bin/bash
# DChat recovery & resilience regression: categories J & N in plugins/DChat/docs/dchat-test-scenarios.yml.
# Third sibling of dchat-transport-e2e.sh (do bytes cross?) and dchat-lifecycle-e2e.sh (do
# conversations survive?): what happens when the machine itself misbehaves (full disk, process
# killed mid-write, external service down, peer on another version or sending garbage).
#
# Defect class hunted: not crashes (those are honest) but `{"ok":true}` answered for a write
# that never reached disk, a false success only noticed after restart.
#
# NOT tested here:
#   - UI (no browser).
#   - A truly full host disk: an 8 MB ext4 file loop-mounted on the VPS and bind-mounted to /data
#     gives the same ENOSPC and survives `docker restart` (tmpfs does not). It does not mimic
#     macOS/APFS running out of space because OTHER processes write.
#   - Overlap: `payload-rusak` touches the same area as `--only=tahan` in dchat-transport-e2e.sh;
#     it adds huge keys, deeply nested values, NUL bytes and broken unicode, and re-asserts
#     "daemon did not silently restart".
#
# Usage:
#   bash plugins/DChat/harness/dchat-recovery-e2e.sh                    # all (~15 minutes)
#   bash plugins/DChat/harness/dchat-recovery-e2e.sh --only=crash-atomic
#     sections: crash-atomic | storage-penuh | presence-mati | skew-versi | payload-rusak
#
# Proving the tests test something (each must go RED):
#     PALSU=crash-atomic  bash ... --only=crash-atomic   (docs deleted after crash)
#     PALSU=storage-penuh bash ... --only=storage-penuh  (disk not filled, so "full" never happens)
#     PALSU=presence-mati bash ... --only=presence-mati  (peer cut off the network, chat really dies)
#     PALSU=skew-versi    bash ... --only=skew-versi     (old peer not connected)
#     PALSU=payload-rusak bash ... --only=payload-rusak  (daemon killed midway, "stays healthy" is false)
#
# Prerequisites:
#   docker --context p2ptest build -t p2pd:lv -f daemons/p2p/Dockerfile daemons/p2p
#   skew-versi needs a second, older image (default p2pd:pre-sentinel, already on the VPS;
#   otherwise see the header of dchat-transport-e2e.sh).
# Ports and container names differ from the other two scripts (13161+, rcpeer-*).
set -uo pipefail

DK="docker --context p2ptest"
HOST=root@72.62.122.22
IMG="${IMG:-p2pd:lv}"
IMG_OLD="${IMG_OLD:-p2pd:pre-sentinel}"
NET=rcdiag
CA=rcpeer-a; CB=rcpeer-b
A=http://127.0.0.1:13161
B=http://127.0.0.1:13162
ONLY="${1:---only=semua}"; ONLY="${ONLY#--only=}"
PALSU="${PALSU:-}"
LULUS=0; GAGAL=0

ok()  { echo "  ✓ $1"; LULUS=$((LULUS+1)); }
bad() { echo "  ✗ $1"; GAGAL=$((GAGAL+1)); }
run() { case "$ONLY" in semua|"$1") return 0;; *) return 1;; esac; }
sabot() { [ "$PALSU" = "$1" ]; }
lapor_sabot() { sabot "$1" && echo "  ⚠ SABOTAGE ACTIVE (PALSU=$1) — this section MUST go red"; return 0; }

PYQ=$(mktemp); cat > "$PYQ" <<'PYA'
import sys, json
expr = sys.argv[1]
try:
    d = json.load(sys.stdin)
except Exception:
    print(""); sys.exit(0)
print(eval(expr))
PYA
q() { python3 "$PYQ" "$1"; }

# The /docs/put body is built in python: `value` is a STRING in the API and bash quoting once produced a silently swallowed 400.
PYPUT=$(mktemp); cat > "$PYPUT" <<'PYB'
import sys, json
sys.stdout.write(json.dumps({"topic": sys.argv[1], "key": sys.argv[2], "value": sys.argv[3]}))
PYB
put_r() {  # $1=url $2=topic $3=key $4=value → print the raw daemon answer
  # The body file must be unique per caller (parallel writers would clobber a shared name);
  # $BASHPID does not exist in bash 3.2 (macOS), mktemp works on both.
  local bd; bd=$(mktemp "/tmp/drc_put.XXXXXX")
  python3 "$PYPUT" "$2" "$3" "$4" > "$bd"
  curl -s -XPOST "$1/docs/put" -H 'content-type: application/json' --data-binary @"$bd"
  rm -f "$bd"
}
put() { local r; r=$(put_r "$@"); case "$r" in *'"ok":true'*) return 0;; *) return 1;; esac; }
kunci_n() { curl -s "$1/docs/entries?topic=$2" | q 'sum(1 for k in d.get("entries",{}) if k.startswith("'$3'"))'; }
sehat() { [ "$(curl -s --max-time 10 "$1/healthz")" = "ok" ]; }
tunggu_sehat() { local i; for i in $(seq 1 "${2:-60}"); do sehat "$1" && return 0; sleep 1; done; return 1; }
eid() { curl -s --max-time 10 "$1/identity" | q 'd["endpoint_id"]'; }

cleanup() { rm -f "$PYQ" "$PYPUT" /tmp/drc_*; }
trap cleanup EXIT

# Peers restart per section: `storage-penuh` needs a tiny /data disk and `skew-versi` a different image.
nyalakan() {  # $1=image A  $2=image B  $3=extra args A (optional)
  $DK network create $NET >/dev/null 2>&1
  $DK rm -f $CA $CB >/dev/null 2>&1
  # shellcheck disable=SC2086
  $DK run -d --name $CA --network $NET -p 127.0.0.1:13161:3040 ${3:-} \
    -e RUST_LOG=info -e P2P_LIVENESS_TTL_MS=60000 -e P2P_LIVENESS_GRACE_MS=30000 \
    "$1" --addr 0.0.0.0:3040 --identity /data/identity.key \
    --allow-origin http://localhost:5758 >/dev/null
  $DK run -d --name $CB --network $NET -p 127.0.0.1:13162:3040 \
    -e RUST_LOG=info -e P2P_LIVENESS_TTL_MS=60000 -e P2P_LIVENESS_GRACE_MS=30000 \
    "$2" --addr 0.0.0.0:3040 --identity /data/identity.key \
    --allow-origin http://localhost:5758 >/dev/null
  pkill -f "13161:127.0.0.1:13161" 2>/dev/null; sleep 1
  ssh -f -N -o ExitOnForwardFailure=yes -L 13161:127.0.0.1:13161 -L 13162:127.0.0.1:13162 $HOST || exit 1
  tunggu_sehat $A 60 && tunggu_sehat $B 60 || { echo "daemon never became healthy"; exit 1; }
  AID=$(eid $A); BID=$(eid $B)
  [ -n "$AID" ] && [ -n "$BID" ] || { echo "empty identity"; exit 1; }
  TOPIC=$(python3 -c "
import hashlib; ids=sorted(['$AID','$BID'])
print(hashlib.sha256(':'.join(ids).encode()).hexdigest())")
  curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$BID\"]}" >/dev/null
  curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$AID\"]}" >/dev/null
  echo "  A=${AID:0:12}…  B=${BID:0:12}…"
}

# ---------------------------------------------------------------- crash-atomic
if run crash-atomic; then
echo
echo "== CRASH ATOMIC: killed repeatedly mid-write → state not corrupted =="
lapor_sabot crash-atomic
# Scenario `recovery-daemon-crash-atomic`: SIGKILL mid-write is the only way to tell whether
# `store.save()` is atomic (write-temp then rename) or writes in place.
nyalakan "$IMG" "$IMG"; sleep 8
BASE=$(date +%s000); TERTULIS=0
for putaran in 1 2 3; do
  ( for n in $(seq 1 40); do put $A "$TOPIC" "msg:$AID:$((BASE + putaran * 1000 + n))" "{\"text\":\"p$putaran-$n\"}" >/dev/null 2>&1; done ) &
  PW=$!
  sleep 2
  $DK kill $CA >/dev/null 2>&1        # SIGKILL MID-write, not after
  wait $PW 2>/dev/null
  # Sabotage must delete docs from inside the container and verify it; a no-op sabotage passes green.
  if sabot crash-atomic; then
    $DK start $CA >/dev/null 2>&1; tunggu_sehat $A 60
    $DK exec $CA sh -c 'rm -rf /data/docs' >/dev/null 2>&1
    SISA_DOCS=$($DK exec $CA sh -c 'ls /data/docs 2>/dev/null | wc -l' 2>/dev/null || echo "?")
    echo "  ⚠ sabotage: /data/docs removed, remaining files=${SISA_DOCS}"
    [ "${SISA_DOCS:-1}" = "0" ] || bad "SABOTAGE FAILED TO SABOTAGE (remaining=$SISA_DOCS) — red/green below is meaningless"
    $DK kill $CA >/dev/null 2>&1
  fi
  $DK start $CA >/dev/null 2>&1
  tunggu_sehat $A 90 || bad "A never became healthy again after SIGKILL round $putaran"
  N=$(kunci_n $A "$TOPIC" "msg:")
  echo "  · round $putaran: $N keys readable after wake-up"
  [ "${N:-0}" -lt "${TERTULIS:-0}" ] 2>/dev/null \
    && bad "history SHRANK after crash ($TERTULIS → $N) — acknowledged writes were lost"
  TERTULIS=${N:-0}
done
[ "$(eid $A)" = "$AID" ] && ok "identity survives 3 SIGKILLs mid-write" \
  || bad "endpoint_id changed — identity.key did not survive"
[ "${TERTULIS:-0}" -gt 0 ] 2>/dev/null && ok "history readable after 3 crashes ($TERTULIS keys, never shrank)" \
  || bad "not a single key survived (=$TERTULIS) — doc corrupt or empty"
# A corrupt doc is often partly readable yet rejects every new write, which users find hard to recognise.
put $A "$TOPIC" "msg:$AID:$(date +%s000)" '{"text":"post-crash"}' \
  && ok "can still write after crash (doc not frozen)" \
  || bad "new write REJECTED after crash — doc partially broken"
fi

# ---------------------------------------------------------------- storage-penuh
if run storage-penuh; then
echo
echo "== FULL STORAGE: disk full → a visible FAILURE, not a false success =="
lapor_sabot storage-penuh
# Scenario `recovery-storage-penuh`. The question is not "can it still write" but whether the
# failure is HONEST; worst case: ok:true, the message looks sent, then vanishes on restart.
# A real tiny disk, not tmpfs: whether the write reached disk can only be answered across
# restarts, and tmpfs is wiped on every container restart.
DISK=/tmp/dchat-recovery-disk.img
MNT=/mnt/dchat-recovery
ssh $HOST "umount $MNT 2>/dev/null; rm -f $DISK; mkdir -p $MNT; \
  dd if=/dev/zero of=$DISK bs=1M count=8 status=none && mkfs.ext4 -q -F $DISK && \
  mount -o loop $DISK $MNT && chmod 777 $MNT" || { bad "failed to prepare the test disk on the VPS"; }
nyalakan "$IMG" "$IMG" "-v $MNT:/data"; sleep 8
BASE=$(date +%s000)
put $A "$TOPIC" "msg:$AID:$BASE" '{"text":"before full"}' \
  && ok "normal write succeeds before the disk is filled (control)" \
  || bad "write already failed before the disk was full — this section does not test what is intended"
# Fill the disk to the brim; `|| true`: dd fails when full, which means it worked.
sabot storage-penuh || $DK exec $CA sh -c 'dd if=/dev/zero of=/data/penuh bs=1k count=8192 2>/dev/null || true' >/dev/null 2>&1
SISA=$($DK exec $CA sh -c "df -k /data | tail -1 | awk '{print \$4}'")
echo "  · free space on /data: ${SISA}KB"
JAWAB=$(put_r $A "$TOPIC" "msg:$AID:$((BASE + 1))" '{"text":"when full"}')
echo "  · daemon answer when full: $(echo "$JAWAB" | head -c 140)"
case "$JAWAB" in
  *'"ok":true'*) bad "daemon answered ok:true on a full disk — the verdict comes after restart" ;;
  *)             ok "daemon openly rejects the write on a full disk (not a false success)" ;;
esac
# A running daemon must not die just because one write failed.
sehat $A && ok "daemon keeps serving after the rejected write (one ENOSPC is not the end)" \
  || bad "daemon went down on a full disk — one failed write took down the whole process"

# Finding to record: at a 100% full disk the daemon may be unable to boot; checked explicitly, then space is freed.
$DK restart $CA >/dev/null 2>&1
if tunggu_sehat $A 45; then
  echo "  · note: daemon CAN still boot with /data at 0KB — more resilient than expected"
else
  echo "  · note: daemon CANNOT boot while /data is 0KB (hard and visible failure, not silent)"
fi
$DK exec $CA sh -c 'rm -f /data/penuh' >/dev/null 2>&1 || \
  ssh $HOST "rm -f $MNT/penuh" >/dev/null 2>&1
$DK restart $CA >/dev/null 2>&1
tunggu_sehat $A 90 || bad "A never became healthy again although space was freed"

# Check identity FIRST: if /data does not persist, "history lost" is just an echo of that.
[ "$(eid $A)" = "$AID" ] && ok "identity survives restart (proof /data persists)" \
  || bad "endpoint_id changed after restart — /data does not persist, the history verdicts below are invalid"
LAMA=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'int("msg:'$AID':'$BASE'" in d.get("entries",{}))')
[ "$LAMA" = "1" ] && ok "history written BEFORE full survives the full-disk condition" \
  || bad "history written BEFORE full was lost too (=$LAMA)"
# The rejected write must not appear: an error answer that was actually stored misleads as much as a lost ok:true.
ADA=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'int("msg:'$AID':'$((BASE + 1))'" in d.get("entries",{}))')
[ "$ADA" = "0" ] && ok "the rejected write was indeed not stored (answer matches reality)" \
  || bad "the write answered with an ERROR was stored (=$ADA) — the answer lied in the opposite direction"
ssh $HOST "umount $MNT 2>/dev/null; rm -f $DISK" >/dev/null 2>&1
fi

# ---------------------------------------------------------------- presence-mati
if run presence-mati; then
echo
echo "== PRESENCE DOWN: external directory service down → chat KEEPS working =="
lapor_sabot presence-mati
# Scenario `ketahanan-presence-server-mati`. presence_url is an EXTERNAL self-hosted service
# that has gone down before (quota exhausted); does its outage drag chat down with it?
nyalakan "$IMG" "$IMG"; sleep 8
# 127.0.0.1:9 = discard port, always refuses instantly inside the container.
curl -s -XPOST $A/config -H 'content-type: application/json' \
  -d '{"presence_url":"http://127.0.0.1:9","presence_name":"uji-mati"}' >/dev/null
sleep 3
T0=$(date +%s)
HASIL=$(curl -s --max-time 30 "$A/presence/search?handle=siapa-pun" | head -c 160)
T1=$(date +%s)
echo "  · /presence/search answered in $((T1 - T0))s: $HASIL"
[ $((T1 - T0)) -lt 25 ] && ok "directory search gives up fast ($((T1 - T0))s), does not hang" \
  || bad "search hung for $((T1 - T0))s — the UI would freeze waiting for a dead service"
sehat $A && ok "daemon stays healthy although presence_url refuses connections" \
  || bad "daemon went down when presence was down"
# Peer-to-peer send/receive does not go through presence at all.
sabot presence-mati && $DK network disconnect $NET $CB >/dev/null 2>&1
TSM=$(date +%s000)
put $A "$TOPIC" "msg:$AID:$TSM" '{"text":"presence down, chat alive"}' >/dev/null
SAMPAI=0
for i in $(seq 1 40); do
  SAMPAI=$(curl -s "$B/docs/entries?topic=$TOPIC" | q 'int("msg:'$AID':'$TSM'" in d.get("entries",{}))')
  [ "$SAMPAI" = "1" ] && break; sleep 2
done
[ "$SAMPAI" = "1" ] && ok "message still crosses with presence down (chat does not depend on it)" \
  || bad "message did not arrive with presence down — presence became a single point of failure"
sabot presence-mati && $DK network connect $NET $CB >/dev/null 2>&1
fi

# ---------------------------------------------------------------- skew-versi
if run skew-versi; then
echo
echo "== VERSION SKEW: OLD × NEW peer → graceful degradation, not silent =="
lapor_sabot skew-versi
# Scenario `ketahanan-skew-versi-protokol`. Real installs are never updated simultaneously;
# plain messages must keep crossing both ways even when one side lacks a new capability.
$DK image inspect "$IMG_OLD" >/dev/null 2>&1 || {
  bad "old image $IMG_OLD missing — this section is SKIPPED, counted as FAILED (see header)"
  echo "  · create it first per the header of dchat-transport-e2e.sh"
}
if $DK image inspect "$IMG_OLD" >/dev/null 2>&1; then
  nyalakan "$IMG" "$IMG_OLD"; sleep 10
  echo "  · A=$IMG (new)  B=$IMG_OLD (old)"
  sabot skew-versi && $DK network disconnect $NET $CB >/dev/null 2>&1
  TSM=$(date +%s000)
  put $A "$TOPIC" "msg:$AID:$TSM" '{"text":"new to old"}' >/dev/null
  S1=0; for i in $(seq 1 45); do
    S1=$(curl -s "$B/docs/entries?topic=$TOPIC" | q 'int("msg:'$AID':'$TSM'" in d.get("entries",{}))')
    [ "$S1" = "1" ] && break; sleep 2; done
  [ "$S1" = "1" ] && ok "message from the NEW kernel arrives at the OLD kernel" \
    || bad "old kernel did not receive the message from the new kernel"
  TSM2=$(date +%s000)
  put $B "$TOPIC" "msg:$BID:$TSM2" '{"text":"old to new"}' >/dev/null
  S2=0; for i in $(seq 1 45); do
    S2=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'int("msg:'$BID':'$TSM2'" in d.get("entries",{}))')
    [ "$S2" = "1" ] && break; sleep 2; done
  [ "$S2" = "1" ] && ok "message from the OLD kernel arrives at the NEW kernel (reverse direction too)" \
    || bad "new kernel did not receive the message from the old kernel"
  sehat $A && sehat $B && ok "both kernels stay healthy side by side" \
    || bad "one kernel went down talking to the other version"
  sabot skew-versi && $DK network connect $NET $CB >/dev/null 2>&1
fi
fi

# ---------------------------------------------------------------- payload-rusak
if run payload-rusak; then
echo
echo "== BROKEN PAYLOAD: garbage from a peer → rejected, daemon stays up =="
lapor_sabot payload-rusak
# Scenario `ketahanan-payload-rusak-tak-crash`. Peer data is data from strangers. The `tahan`
# section of dchat-transport-e2e.sh covers broken JSON, non-hex topic and a 500KB value; this
# adds a huge key, deep nesting, NUL bytes mid-text and invalid unicode.
nyalakan "$IMG" "$IMG"; sleep 8
ID0=$(eid $A)
KIRIM=(
  '{"topic":"bukan-hex-sama-sekali","key":"msg:x:1","value":"halo"}'
  '{"topic":"'"$TOPIC"'","key":"","value":"empty key"}'
  '{"topic":"'"$TOPIC"'"}'
  'not json at all {{{'
  '[]'
  'null'
)
for body in "${KIRIM[@]}"; do
  curl -s --max-time 15 -XPOST $A/docs/put -H 'content-type: application/json' --data-binary "$body" >/dev/null 2>&1
done
# 64 KB key and 2000-level nesting usually find parser limits, not application limits.
python3 -c "
import json,sys
sys.stdout.write(json.dumps({'topic':'$TOPIC','key':'msg:'+'k'*65536+':1','value':'x'}))" > /tmp/drc_big.json
curl -s --max-time 20 -XPOST $A/docs/put -H 'content-type: application/json' --data-binary @/tmp/drc_big.json >/dev/null 2>&1
python3 -c "
import json,sys
v='['*2000+']'*2000
sys.stdout.write(json.dumps({'topic':'$TOPIC','key':'msg:sarang:1','value':v}))" > /tmp/drc_deep.json
curl -s --max-time 20 -XPOST $A/docs/put -H 'content-type: application/json' --data-binary @/tmp/drc_deep.json >/dev/null 2>&1
# NUL bytes and broken unicode in a value would blow up later at the receiver when rendered.
python3 -c "
import json,sys
sys.stdout.write(json.dumps({'topic':'$TOPIC','key':'msg:nol:1','value':'a b\ud800c'}))" > /tmp/drc_nul.json
curl -s --max-time 20 -XPOST $A/docs/put -H 'content-type: application/json' --data-binary @/tmp/drc_nul.json >/dev/null 2>&1

sabot payload-rusak && { $DK kill $CA >/dev/null 2>&1; sleep 2; }
sehat $A && ok "daemon still answers after 10 kinds of broken input" \
  || bad "daemon went down from broken input"
[ "$(eid $A)" = "$ID0" ] && ok "endpoint_id unchanged (no silent restart hiding a crash)" \
  || bad "identity changed — daemon restarted silently, the 'stays healthy' above is invalid"
# After all that, the normal path must still work.
TSM=$(date +%s000)
put $A "$TOPIC" "msg:$AID:$TSM" '{"text":"still sane"}' \
  && ok "normal write still accepted after the garbage barrage" \
  || bad "normal path broken after the garbage"
fi

echo
echo "== SUMMARY: $LULUS passed, $GAGAL failed =="
[ -n "$PALSU" ] && echo "   (PALSU=$PALSU active — the RED results above are expected)"
[ "$LULUS" = "0" ] && [ "$GAGAL" = "0" ] && { echo "   ZERO assertions ran — that is a FAILURE, not a pass"; exit 1; }
echo "Cleanup: $DK rm -f $CA $CB && $DK network rm $NET"
exit $([ $GAGAL -eq 0 ] && echo 0 || echo 1)
