#!/bin/bash
# Kompatibilitas LINTAS VERSI KERNEL untuk rotasi kunci grup — dua p2pd polos dari dua binary
# berbeda, benar-benar saling bicara di VPS kemenpora-dev:
#   BARU (p2pd:lv)  = HEAD, `topic_keys` = DAFTAR kunci per topik (batas 64)
#   LAMA (p2pd:old) = 315b811, `topic_keys` = SATU kunci per topik (sebelum rotasi ada)
#
# Yang dijawab: apakah node yang belum di-update ikut rusak saat sebuah grup dirotasi. Kernel
# tak berubah di kabelnya (kunci hidup di memori, selalu didaftarkan ulang oleh FE), jadi
# hipotesisnya: peer lama tetap bisa bicara memakai kunci TERAKHIR yang ia terima, tapi
# kehilangan riwayat sebelum rotasi — sebab ia cuma sanggup memegang satu kunci. Uji ini
# memaksa hipotesis itu dibuktikan, bukan diasumsikan.
#
# Prasyarat (sekali):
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
# Key yang TIDAK ADA wajib "tak terbaca" (dan penanda kernel berawalan byte \x01 — tanpa itu
# predikatnya tak pernah benar dan semuanya tampak hijau).
baca() { curl -s "$1/docs/entries?topic=$TOPIC" | q "int('$2' in d['entries'] and not d['entries']['$2'].startswith('\x01dlenc1:'))"; }
ada()  { curl -s "$1/docs/entries?topic=$TOPIC" | q "int('$2' in d['entries'])"; }

cleanup() { pkill -f "13151:127.0.0.1:13151" 2>/dev/null; rm -f "$PYQ"; }
trap cleanup EXIT

echo "== Dua peer beda versi kernel di VPS kemenpora-dev =="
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
[ -n "$NID" ] && [ -n "$OID" ] || { echo "daemon tak menjawab"; exit 1; }
echo "  BARU=${NID:0:12}…  LAMA=${OID:0:12}…"

TOPIC=$(rnd); K0=$(rnd); K1=$(rnd)
curl -s -XPOST $NEW/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$OID\"]}" >/dev/null
curl -s -XPOST $OLD/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$NID\"]}" >/dev/null
sleep 12

key() { curl -s -XPOST "$1/docs/key" -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"key_hex\":\"$2\"}" >/dev/null; }
tulis() { curl -s -XPOST "$1/docs/put" -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"key\":\"$2\",\"value\":\"$3\"}" >/dev/null; }

echo
echo "== Sebelum rotasi: satu kunci, dua versi =="
key $NEW $K0; key $OLD $K0
tulis $NEW m0 "dari-baru-sebelum-rotasi"; sleep 6
tulis $OLD m1 "dari-lama-sebelum-rotasi"; sleep 8
[ "$(ada $OLD m0)" = "1" ] && ok "doc menyeberang BARU→LAMA (tak ada incompat wire)" || bad "m0 tak sampai ke peer lama"
[ "$(ada $NEW m1)" = "1" ] && ok "doc menyeberang LAMA→BARU" || bad "m1 tak sampai ke peer baru"
[ "$(baca $OLD m0)" = "1" ] && ok "peer LAMA mendekripsi tulisan peer BARU" || bad "peer lama gagal mendekripsi m0"
[ "$(baca $NEW m1)" = "1" ] && ok "peer BARU mendekripsi tulisan peer LAMA" || bad "peer baru gagal mendekripsi m1"

echo
echo "== Rotasi: kedua sisi didaftari riwayat penuh, urut lama → baru (persis registerKey FE) =="
key $NEW $K0; key $NEW $K1
key $OLD $K0; key $OLD $K1     # kernel lama hanya menyimpan yang TERAKHIR (K1)
tulis $NEW m2 "dari-baru-sesudah-rotasi"; sleep 6
tulis $OLD m3 "dari-lama-sesudah-rotasi"; sleep 8

[ "$(baca $OLD m2)" = "1" ] && ok "peer LAMA tetap ikut bicara sesudah rotasi (baca pesan kunci baru)" \
  || bad "peer lama tak bisa membaca pesan sesudah rotasi — rotasi MEMUTUS peer lama"
[ "$(baca $NEW m3)" = "1" ] && ok "tulisan peer LAMA sesudah rotasi terbaca peer BARU" \
  || bad "peer baru tak bisa membaca m3 — peer lama mengenkripsi dgn kunci yang salah"
[ "$(baca $NEW m0)" = "1" ] && [ "$(baca $NEW m1)" = "1" ] \
  && ok "peer BARU tetap membaca SELURUH riwayat sebelum rotasi" || bad "peer baru kehilangan riwayat"

# Harga versi lama, dipatok eksplisit supaya tak dikira baik-baik saja: satu kunci per topik =
# riwayat sebelum rotasi mati DI SISINYA SENDIRI. Ini alasan `topic_keys` jadi daftar di HEAD.
[ "$(baca $OLD m0)" = "0" ] && [ "$(baca $OLD m1)" = "0" ] \
  && ok "harga versi lama terkonfirmasi: riwayat sebelum rotasi terkunci di sisinya" \
  || bad "peer lama TERNYATA masih membaca riwayat — asumsi 'satu kunci' keliru, periksa ulang"

echo
echo "== $LULUS lulus, $GAGAL gagal =="
$DK rm -f xvpeer-new xvpeer-old >/dev/null 2>&1
[ "$GAGAL" -eq 0 ]
