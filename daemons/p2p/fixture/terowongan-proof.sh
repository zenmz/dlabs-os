#!/usr/bin/env bash
# Proof of `terowongand`, the tunnel-only binary for machines that must not carry DLabsOS.
#
# Runs the same eight assertions as `stream-proof.sh` against the other binary, since both must
# really share the `terowongan` crate. Extra parts: 9 (reported `lapisan` must differ between
# p2pd and terowongand) and 10 (no contact gate exists here, so part 4 proves the `peers` list alone).
# Limits: one machine (no NAT/relay/hole-punch); installation (image, compose, volume) is untouched.
# To prove this script can go RED, loosen the peers check in terowongan/src/lib.rs: parts 4 and 6
# and `stream-proof.sh` must all fail.
set -uo pipefail

AKAR="$(cd "$(dirname "$0")/../../.." && pwd)"
KERJA="${KERJA:-/tmp/terowongan-proof}"
BIN="$AKAR/daemons/p2p/target/debug/terowongand"
BIN_P2PD="$AKAR/daemons/p2p/target/debug/p2pd"
ASAL_PY="$AKAR/daemons/p2p/fixture/asal.py"

PORT_ASAL=3169        # origin server, loopback of the "destination" machine
HTTP_A=3161; HTTP_B=3162; HTTP_C=3163
HTTP_P2PD=3165        # plain p2pd, used ONLY to compare `lapisan`
T_PANEL=3171          # A → B, nama `panel`    (valid)
T_CURI=3172           # A → B, nama `curi`     (name not exposed)
T_C_PANEL=3173        # C → B, nama `panel`    (C not in the peers list)
T_C_KHUSUS=3174       # C → B, nama `khusus-c` (valid)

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
echo "== build terowongand + p2pd"
if ! (cd "$AKAR/daemons/p2p" && cargo build -p terowongand -p p2pd 2>&1 | tail -3); then
  echo "   build FAILED — stopping (running a stale binary is a false proof)"; exit 1
fi
[ -x "$BIN" ] || { echo "   $BIN missing"; exit 1; }
[ -x "$BIN_P2PD" ] || { echo "   $BIN_P2PD missing"; exit 1; }

rm -rf "$KERJA"; mkdir -p "$KERJA"/{a,b,c,p}
for d in a b c p; do echo '{}' > "$KERJA/$d/config.json"; echo '{}' > "$KERJA/$d/streams.json"; done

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
id_dari() { curl -s "http://127.0.0.1:$1/identity" | python3 -c 'import sys,json;print(json.load(sys.stdin)["endpoint_id"])'; }

echo "== start origin server + three terowongand (identity round)"
python3 "$ASAL_PY" "$PORT_ASAL" & PID+=("$!")
tunggu_http "http://127.0.0.1:$PORT_ASAL/halo" 10 || { echo "origin server did not start"; exit 1; }

nyalakan a "$HTTP_A"; nyalakan b "$HTTP_B"; nyalakan c "$HTTP_C"
for p in "$HTTP_A" "$HTTP_B" "$HTTP_C"; do
  tunggu_http "http://127.0.0.1:$p/healthz" 30 || { echo "terowongand :$p did not start"; exit 1; }
done
ID_A=$(id_dari "$HTTP_A"); ID_B=$(id_dari "$HTTP_B"); ID_C=$(id_dari "$HTTP_C")
echo "   A=$ID_A"; echo "   B=$ID_B"; echo "   C=$ID_C"

echo "== write streams.json then restart (config loads at boot)"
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
  tunggu_http "http://127.0.0.1:$p/healthz" 30 || { echo "terowongand :$p did not restart"; exit 1; }
done

# Identity must survive the restart, or every assertion below fails for the wrong reason.
echo
echo "== 0. identity survives the restart"
cek "A unchanged" "$(id_dari "$HTTP_A")" "$ID_A"
cek "B unchanged" "$(id_dari "$HTTP_B")" "$ID_B"

echo "== 1. bytes cross: GET through the tunnel = direct GET"
ISI=$(curl -s --max-time 20 "http://127.0.0.1:$T_PANEL/halo")
cek "body through tunnel" "$ISI" "$(curl -s "http://127.0.0.1:$PORT_ASAL/halo")"

echo "== 2. return path stays open after the request ends (SSE path)"
MULAI=$(date +%s)
BARIS=$(curl -s --max-time 20 "http://127.0.0.1:$T_PANEL/aliran" | grep -c . )
LAMA=$(( $(date +%s) - MULAI ))
cek "stream lines received" "$BARIS" "10"
if [ "$LAMA" -ge 2 ]; then ok "stream lasted ${LAMA}s (>= 2)"
else gagal "stream only ${LAMA}s — did the return path close too?"; fi

echo "== 3. large payload intact"
MD5=$(curl -s --max-time 60 "http://127.0.0.1:$T_PANEL/besar" | md5 -q 2>/dev/null || \
      curl -s --max-time 60 "http://127.0.0.1:$T_PANEL/besar" | md5sum | cut -d' ' -f1)
cek "md5 5 MiB" "$MD5" "$(curl -s "http://127.0.0.1:$PORT_ASAL/besar" | (md5 -q 2>/dev/null || md5sum | cut -d' ' -f1))"

echo "== 4. peer outside the list is REFUSED — no contact gate at all"
if curl -sf --max-time 15 "http://127.0.0.1:$T_C_PANEL/halo" >/dev/null 2>&1; then
  gagal "C got through on the panel entry — the peers list blocks nothing"
else ok "C refused on the panel entry"; fi

echo "== 5. control: C succeeds through their own entry"
ISI_C=$(curl -s --max-time 20 "http://127.0.0.1:$T_C_KHUSUS/halo")
cek "body through C's entry" "$ISI_C" "$(curl -s "http://127.0.0.1:$PORT_ASAL/halo")"

echo "== 6. unexposed name is REFUSED (A asks for curi)"
if curl -sf --max-time 15 "http://127.0.0.1:$T_CURI/halo" >/dev/null 2>&1; then
  gagal "name curi got through"
else ok "name curi refused"; fi

echo "== 7. /streams reports gates and config defects"
S=$(curl -s "http://127.0.0.1:$HTTP_B/streams")
cek "effective expose entries" "$(echo "$S" | python3 -c 'import sys,json;print(len(json.load(sys.stdin)["expose"]))')" "2"
cek "rejected config entries" "$(echo "$S" | python3 -c 'import sys,json;print(len(json.load(sys.stdin)["ditolak_saat_muat"]))')" "1"
if echo "$S" | python3 -c 'import sys,json;sys.exit(0 if "loopback" in json.load(sys.stdin)["ditolak_saat_muat"][0]["alasan"] else 1)'; then
  ok "defect reason mentions loopback"
else gagal "defect reason does not mention loopback"; fi
ALASAN=$(echo "$S" | python3 -c 'import sys,json;print(" | ".join(t["alasan"] for t in json.load(sys.stdin)["tolakan_terakhir"]))')
if [ -n "$ALASAN" ]; then ok "refusals recorded: $ALASAN"; else gagal "no refusals recorded"; fi

echo "== 8. bytes are counted, not claimed"
BYTE=$(echo "$S" | python3 -c 'import sys,json;print(sum(e["byte_dari_tujuan"] for e in json.load(sys.stdin)["expose"]))')
if [ "$BYTE" -gt 5000000 ]; then ok "byte_dari_tujuan = $BYTE (> 5 MB)"
else gagal "byte_dari_tujuan = $BYTE"; fi

echo "== 9. reported gate layers DIFFER from p2pd"
LAP_T=$(echo "$S" | python3 -c 'import sys,json;print(",".join(json.load(sys.stdin)["lapisan"]))')
cek "lapisan terowongand" "$LAP_T" "peers"

"$BIN_P2PD" --addr "127.0.0.1:$HTTP_P2PD" --identity "$KERJA/p/identity.key" \
  --config "$KERJA/p/config.json" > "$KERJA/p/log" 2>&1 &
PID+=("$!")
if tunggu_http "http://127.0.0.1:$HTTP_P2PD/healthz" 30; then
  LAP_P=$(curl -s "http://127.0.0.1:$HTTP_P2PD/streams" | python3 -c 'import sys,json;print(",".join(json.load(sys.stdin)["lapisan"]))')
  cek "lapisan p2pd" "$LAP_P" "peers,kontak"
  if [ "$LAP_P" != "$LAP_T" ]; then ok "the two binaries declare different gates"
  else gagal "both binaries report the same layers — one of them is lying"; fi
else
  gagal "comparison p2pd did not start — part 9 tests nothing"
fi

echo
if [ "$GAGAL" -eq 0 ]; then echo "ALL GREEN"; else echo "$GAGAL ASSERTIONS FAILED"; exit 1; fi
