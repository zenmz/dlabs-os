#!/usr/bin/env bash
# Proof of the `stream` pipe (gated byte tunnel): three plain p2pd on one machine.
#
# Every part demanding a REFUSAL is paired with one demanding SUCCESS through the same daemon,
# otherwise "refused" is indistinguishable from "the tunnel is simply broken".
# Limits: all three daemons share one machine (no NAT/relay/hole-punch), and the contact gate is
# untestable here because the mDNS bridge makes LAN neighbours known contacts.
# To prove this script can go RED, loosen a gate in src/stream.rs (e.g. let every peer through):
# parts 4 and 6 must fail.
set -uo pipefail

AKAR="$(cd "$(dirname "$0")/../../.." && pwd)"
KERJA="${KERJA:-/tmp/p2p-stream-proof}"
BIN="$AKAR/daemons/p2p/target/debug/p2pd"
ASAL_PY="$AKAR/daemons/p2p/fixture/asal.py"

PORT_ASAL=3149        # origin server, loopback of the "destination" machine
HTTP_A=3141; HTTP_B=3142; HTTP_C=3143
T_PANEL=3151          # A → B, nama `panel`   (valid)
T_CURI=3152           # A → B, nama `curi`    (name not exposed)
T_C_PANEL=3153        # C → B, nama `panel`   (C not in the peers list)
T_C_KHUSUS=3154       # C → B, nama `khusus-c` (valid)

GAGAL=0
ok()    { echo "   ok    $1"; }
gagal() { echo "   FAIL  $1"; GAGAL=$((GAGAL + 1)); }
cek()   { if [ "$2" = "$3" ]; then ok "$1 = $2"; else gagal "$1 = $2 (expected $3)"; fi; }

bersih() {
  for p in "${PID[@]:-}"; do [ -n "$p" ] && kill "$p" 2>/dev/null; done
  wait 2>/dev/null
}
trap bersih EXIT
PID=()

# build: check the exit code, a failed build would leave a stale passing binary
echo "== build p2pd"
if ! (cd "$AKAR/daemons/p2p" && cargo build 2>&1 | tail -3); then
  echo "   build FAILED — stopping (running a stale binary is a false proof)"; exit 1
fi
[ -x "$BIN" ] || { echo "   $BIN missing"; exit 1; }

rm -rf "$KERJA"; mkdir -p "$KERJA"/{a,b,c}
for d in a b c; do echo '{}' > "$KERJA/$d/config.json"; echo '{}' > "$KERJA/$d/streams.json"; done

nyalakan() { # $1=letter $2=http port
  "$BIN" --addr "127.0.0.1:$2" --identity "$KERJA/$1/identity.key" \
    --config "$KERJA/$1/config.json" > "$KERJA/$1/log" 2>&1 &
  PID+=("$!")
}
matikan() { # $1=http port — find the pid listening there
  local pid; pid=$(lsof -ti tcp:"$1" -s tcp:LISTEN 2>/dev/null | head -1)
  if [ -n "$pid" ]; then kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null; fi
  while lsof -ti tcp:"$1" -s tcp:LISTEN >/dev/null 2>&1; do sleep 0.2; done
}
tunggu_http() { # $1=url $2=seconds
  local n=0
  while [ $n -lt "${2:-20}" ]; do
    curl -sf --max-time 2 "$1" >/dev/null 2>&1 && return 0
    sleep 1; n=$((n + 1))
  done
  return 1
}

echo "== start origin server + three p2pd (identity round)"
python3 "$ASAL_PY" "$PORT_ASAL" & PID+=("$!")
tunggu_http "http://127.0.0.1:$PORT_ASAL/halo" 10 || { echo "origin server did not start"; exit 1; }

nyalakan a "$HTTP_A"; nyalakan b "$HTTP_B"; nyalakan c "$HTTP_C"
for p in "$HTTP_A" "$HTTP_B" "$HTTP_C"; do
  tunggu_http "http://127.0.0.1:$p/healthz" 30 || { echo "p2pd :$p did not start"; exit 1; }
done
ID_A=$(curl -s "http://127.0.0.1:$HTTP_A/identity" | python3 -c 'import sys,json;print(json.load(sys.stdin)["endpoint_id"])')
ID_B=$(curl -s "http://127.0.0.1:$HTTP_B/identity" | python3 -c 'import sys,json;print(json.load(sys.stdin)["endpoint_id"])')
ID_C=$(curl -s "http://127.0.0.1:$HTTP_C/identity" | python3 -c 'import sys,json;print(json.load(sys.stdin)["endpoint_id"])')
echo "   A=$ID_A"; echo "   B=$ID_B"; echo "   C=$ID_C"

# B must know A and C (destination-side contact gate).
for id in "$ID_A" "$ID_C"; do
  curl -s -X POST "http://127.0.0.1:$HTTP_B/crdt/contacts" \
    -H 'content-type: application/json' -d "{\"endpoint_id\":\"$id\"}" >/dev/null
done
curl -s -X POST "http://127.0.0.1:$HTTP_A/crdt/contacts" -H 'content-type: application/json' \
  -d "{\"endpoint_id\":\"$ID_B\"}" >/dev/null
curl -s -X POST "http://127.0.0.1:$HTTP_C/crdt/contacts" -H 'content-type: application/json' \
  -d "{\"endpoint_id\":\"$ID_B\"}" >/dev/null

echo "== write streams.json then restart (config loads at boot)"
# `panel` only for A, `khusus-c` only for C; one deliberately BAD entry (non-loopback) must be
# rejected without dropping the healthy ones.
cat > "$KERJA/b/streams.json" <<JSON
{"expose":[
  {"nama":"panel","addr":"127.0.0.1:$PORT_ASAL","peers":["$ID_A"]},
  {"nama":"khusus-c","addr":"127.0.0.1:$PORT_ASAL","peers":["$ID_C"]},
  {"nama":"buruk","addr":"0.0.0.0:$PORT_ASAL","peers":["$ID_A"]}
]}
JSON
cat > "$KERJA/a/streams.json" <<JSON
{"forward":[
  {"nama":"panel","peer":"$ID_B","listen":"127.0.0.1:$T_PANEL"},
  {"nama":"curi","peer":"$ID_B","listen":"127.0.0.1:$T_CURI"}
]}
JSON
cat > "$KERJA/c/streams.json" <<JSON
{"forward":[
  {"nama":"panel","peer":"$ID_B","listen":"127.0.0.1:$T_C_PANEL"},
  {"nama":"khusus-c","peer":"$ID_B","listen":"127.0.0.1:$T_C_KHUSUS"}
]}
JSON

for p in "$HTTP_A" "$HTTP_B" "$HTTP_C"; do matikan "$p"; done
PID=("${PID[0]}")   # keep the origin server
nyalakan a "$HTTP_A"; nyalakan b "$HTTP_B"; nyalakan c "$HTTP_C"
for p in "$HTTP_A" "$HTTP_B" "$HTTP_C"; do
  tunggu_http "http://127.0.0.1:$p/healthz" 30 || { echo "p2pd :$p did not restart"; exit 1; }
done

echo
echo "== 1. bytes cross: GET through the tunnel = direct GET"
LANGSUNG=$(curl -s "http://127.0.0.1:$PORT_ASAL/halo")
tunggu_http "http://127.0.0.1:$T_PANEL/halo" 40 >/dev/null
LEWAT=$(curl -s --max-time 20 "http://127.0.0.1:$T_PANEL/halo")
cek "body through tunnel" "$LEWAT" "$LANGSUNG"

echo "== 2. return path stays open after the request ends (SSE path)"
MULAI=$(date +%s)
BARIS=$(curl -s --max-time 30 "http://127.0.0.1:$T_PANEL/aliran" | grep -c '^data:')
DURASI=$(( $(date +%s) - MULAI ))
cek "stream lines received" "$BARIS" "10"
# Closing both directions on first EOF would cut the reply early: assert both line count and duration.
if [ "$DURASI" -ge 2 ]; then ok "stream lasted ${DURASI}s (>= 2)"; else gagal "stream only ${DURASI}s — did the return path close too?"; fi

echo "== 3. large payload intact"
MD5_ASAL=$(python3 "$ASAL_PY" --md5-besar)
MD5_LEWAT=$(curl -s --max-time 60 "http://127.0.0.1:$T_PANEL/besar" | md5 -q 2>/dev/null || \
            curl -s --max-time 60 "http://127.0.0.1:$T_PANEL/besar" | md5sum | cut -d' ' -f1)
cek "md5 5 MiB" "$MD5_LEWAT" "$MD5_ASAL"

echo '== 4. peer outside the list is REFUSED (C asks for panel)'
if curl -sf --max-time 15 "http://127.0.0.1:$T_C_PANEL/halo" >/dev/null 2>&1; then
  gagal "C got through an entry that is not theirs"
else
  ok "C refused on the panel entry"
fi

echo "== 5. control: C succeeds through their own entry"
tunggu_http "http://127.0.0.1:$T_C_KHUSUS/halo" 40 >/dev/null
LEWAT_C=$(curl -s --max-time 20 "http://127.0.0.1:$T_C_KHUSUS/halo")
cek "body through C's entry" "$LEWAT_C" "$LANGSUNG"

echo '== 6. unexposed name is REFUSED (A asks for curi)'
if curl -sf --max-time 15 "http://127.0.0.1:$T_CURI/halo" >/dev/null 2>&1; then
  gagal "unexposed name was served"
else
  ok "name curi refused"
fi

echo "== 7. /streams reports gates and config defects"
S=$(curl -s "http://127.0.0.1:$HTTP_B/streams")
CACAT=$(echo "$S" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(len(d["ditolak_saat_muat"]))')
ALASAN_CACAT=$(echo "$S" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(d["ditolak_saat_muat"][0]["alasan"] if d["ditolak_saat_muat"] else "")')
TOLAKAN=$(echo "$S" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(len(d["tolakan_terakhir"]))')
ALASAN=$(echo "$S" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(" | ".join(t["alasan"] for t in d["tolakan_terakhir"]))')
EXPOSE=$(echo "$S" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(len(d["expose"]))')
cek "effective expose entries" "$EXPOSE" "2"
cek "rejected config entries" "$CACAT" "1"
case "$ALASAN_CACAT" in *loopback*) ok "defect reason mentions loopback" ;; *) gagal "defect reason: $ALASAN_CACAT" ;; esac
if [ "$TOLAKAN" -ge 2 ]; then ok "refusals recorded ($TOLAKAN): $ALASAN"; else gagal "refusals recorded $TOLAKAN (expected >= 2)"; fi

echo "== 8. bytes are counted, not claimed"
BYTE=$(echo "$S" | python3 -c '
import sys,json
d=json.load(sys.stdin)
p=[e for e in d["expose"] if e["nama"]=="panel"][0]
print(p["byte_dari_tujuan"])')
# 5 MiB went through; a lower count means the counter misses the real path.
if [ "$BYTE" -gt 5000000 ]; then ok "byte_dari_tujuan = $BYTE (> 5 MB)"; else gagal "byte_dari_tujuan = $BYTE"; fi

echo
if [ "$GAGAL" -eq 0 ]; then echo "ALL GREEN"; else echo "$GAGAL ASSERTIONS FAILED"; fi
exit "$GAGAL"
