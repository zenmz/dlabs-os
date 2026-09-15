#!/bin/bash
# Regresi ROTASI KUNCI GRUP DChat — tiga p2pd POLOS (kernel saja, tanpa Laravel/browser).
# Menjawab dua hal yang tak bisa dijawab unit test: apakah riwayat grup tetap terbaca sesudah
# rotasi BERUNTUN yang melewati batas lama (8), dan apakah anggota yang dikeluarkan benar-benar
# kehilangan pesan berikutnya sementara pesan lamanya tetap terbaca.
#
# Skrip ini meniru persis yang dilakukan frontend, bukan versi yang disederhanakan:
#   - kunci grup = 32-byte acak per epoch (`lib/groups.js::genGroupKey`)
#   - tiap kali percakapan dibuka / kunci berubah, SELURUH riwayat kunci didaftarkan ulang
#     urut PALING LAMA → PALING BARU (`stores/conversations.svelte.js::registerKey`)
#   - yang dikeluarkan tak pernah menerima kunci epoch berikutnya
#
# Pakai:
#   bash plugins/DChat/harness/dchat-group-rotation-e2e.sh --local=/path/ke/p2pd   # tiga daemon lokal
#   bash plugins/DChat/harness/dchat-group-rotation-e2e.sh                         # tiga container VPS
#
# Prasyarat mode VPS (sekali):
#   docker --context kemenpora-dev build -t p2pd:lv -f daemons/p2p/Dockerfile daemons/p2p
#
# CATATAN --allow-origin: JANGAN isi '*' — tower-http panic saat boot dan daemon mati sebelum
# melayani apa pun (pelajaran dari dchat-transport-e2e.sh).
set -uo pipefail

MODE_LOCAL=""
case "${1:-}" in --local=*) MODE_LOCAL="${1#--local=}";; esac

LULUS=0; GAGAL=0
ok()  { echo "  ✓ $1"; LULUS=$((LULUS+1)); }
bad() { echo "  ✗ $1"; GAGAL=$((GAGAL+1)); }

# Helper JSON di file terpisah — python3 -c ber-f-string di dalam string bash gagal diam-diam
# dan asersinya melaporkan GAGAL untuk produk yang sebenarnya benar (pelajaran 2026-08-15).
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

# Berapa pesan yang MASIH terbaca (tanpa marker `\x01dlenc1:`) di satu node.
PYC=$(mktemp); cat > "$PYC" <<'PY'
import sys, json
d = json.load(sys.stdin)["entries"]
awal = sys.argv[1]
terbaca = [k for k, v in d.items() if k.startswith(awal) and not v.startswith("\x01dlenc1:")]
print(len(terbaca))
PY
terbaca() { curl -s "$1/docs/entries?topic=$TOPIC" | python3 "$PYC" "${2:-m}"; }
punya()  { curl -s "$1/docs/entries?topic=$TOPIC" | q "sum(1 for k in d['entries'] if k.startswith('${2:-m}'))"; }
# Key yang TIDAK ADA wajib dinilai "tak terbaca". Versi pertama skrip ini memakai
# `entries.get(k,'')` lalu menguji "bukan ciphertext" — string kosong lolos, sehingga node yang
# doc-nya tak pernah sampai malah dilaporkan LULUS membaca. Jangan diringkas lagi jadi satu get.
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
  echo "== Tiga daemon lokal dari $MODE_LOCAL =="
  [ -x "$MODE_LOCAL" ] || { echo "binary tak ada/tak executable"; exit 1; }
  RUNTIME=$(mktemp -d)
  i=0
  for port in 13141 13142 13143; do
    i=$((i+1)); mkdir -p "$RUNTIME/n$i"
    # Runtime dir = induk --identity: TIDAK menyentuh storage produksi (storage/daemons/p2p).
    "$MODE_LOCAL" --addr 127.0.0.1:$port --identity "$RUNTIME/n$i/identity.key" \
      --config "$RUNTIME/n$i/config.json" > "$RUNTIME/n$i/log.txt" 2>&1 &
    PIDS+=($!)
  done
  sleep 8
else
  echo "== Tiga container p2pd polos di VPS kemenpora-dev =="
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
[ -n "$AID" ] && [ -n "$BID" ] && [ -n "$CID" ] || { echo "daemon tak menjawab"; exit 1; }
echo "  A=${AID:0:12}…  B=${BID:0:12}…  C=${CID:0:12}…"

TOPIC=$(rnd)
# JANGAN pakai daftar "url:id:id" lalu dipotong `${n%%:*}` — URL-nya sendiri mengandung titik
# dua (`http://127.0.0.1:13141`), jadi potongannya jadi "http", curl gagal senyap, dan SELURUH
# uji lintas-peer melapor 0 seolah gossip yang rusak. Tiga panggilan eksplisit saja.
join() { curl -s -XPOST "$1/docs" -H 'content-type: application/json' \
  -d "{\"topic\":\"$TOPIC\",\"members\":[\"$2\",\"$3\"]}"; }
[ "$(join $A "$BID" "$CID" | q "d.get('ok')")" = "True" ] || { echo "join A gagal"; exit 1; }
[ "$(join $B "$AID" "$CID" | q "d.get('ok')")" = "True" ] || { echo "join B gagal"; exit 1; }
[ "$(join $C "$AID" "$BID" | q "d.get('ok')")" = "True" ] || { echo "join C gagal"; exit 1; }
sleep 12

# Daftarkan seluruh riwayat kunci, lama → baru, persis registerKey frontend.
KEYS=()
daftar() { local node=$1 i; for (( i=${#KEYS[@]}-1; i>=0; i-- )); do
  curl -s -XPOST $node/docs/key -H 'content-type: application/json' \
    -d "{\"topic\":\"$TOPIC\",\"key_hex\":\"${KEYS[$i]}\"}" >/dev/null; done; }
tulis() { curl -s -XPOST $A/docs/put -H 'content-type: application/json' \
  -d "{\"topic\":\"$TOPIC\",\"key\":\"m$1\",\"value\":\"pesan-epoch-$1\"}" >/dev/null; }

echo
echo "== Epoch 0: bertiga satu grup =="
KEYS=("$(rnd)"); daftar $A; daftar $B; daftar $C
tulis 0; sleep 6
# Gerbang: kalau doc-nya tak sampai ke peer lain, SEMUA asersi sesudah ini jadi tak berarti
# (dan gampang terbaca "lulus" kalau pengecekannya ceroboh). Di satu host macOS, gossip MergeDoc
# antar daemon lokal memang kerap tak connect — di situ jalankan mode VPS, bukan --local.
if [ "$(punya $B)" = "0" ] || [ "$(punya $C)" = "0" ]; then
  bad "doc tak sampai ke B/C — lingkungan tak sanggup menguji sisi penerima (B=$(punya $B) C=$(punya $C))"
  echo "  (sisa asersi lintas-peer DILEWATI; yang di bawah hanya menguji node penulis)"
  LINTAS_PEER=0
else
  LINTAS_PEER=1
fi
[ "$(satu $C m0)" = "1" ] && ok "C membaca pesan epoch 0" || bad "C tak membaca pesan epoch 0"

echo
echo "== C dikeluarkan, lalu 10 rotasi beruntun (melewati batas LAMA 8) =="
for e in $(seq 1 10); do
  KEYS=("$(rnd)" "${KEYS[@]}")   # terbaru di depan (bentuk simpanan FE)
  daftar $A; daftar $B           # C sengaja TIDAK menerima kunci baru
  tulis $e; sleep 1
done
sleep 8

TA=$(terbaca $A); TB=$(terbaca $B); TC=$(terbaca $C)
[ "$TA" = "11" ] && ok "A membaca SELURUH 11 pesan (riwayat selamat melewati rotasi ke-8)" \
  || bad "A cuma membaca $TA dari 11 — riwayat mati di batas kunci"
if [ "$LINTAS_PEER" = "1" ]; then
  [ "$TB" = "11" ] && ok "B (anggota tersisa) juga membaca 11 pesan" \
    || bad "B cuma membaca $TB dari 11"
  [ "$TC" = "1" ] && ok "C yang dikeluarkan tetap membaca pesan lamanya saja (1)" \
    || bad "C membaca $TC pesan — seharusnya cuma epoch 0"
else
  echo "  – asersi B/C dilewati (doc tak sampai; B=$TB C=$TC, angka ini tak bisa dibaca sbg hasil)"
fi

echo
echo "== Lanjut sampai 70 rotasi: batas 64 memotong yang PALING LAMA, bukan acak =="
for e in $(seq 11 70); do
  KEYS=("$(rnd)" "${KEYS[@]}")
  daftar $A; daftar $B
  tulis $e
done
sleep 8

TA=$(terbaca $A)
# 71 kunci didaftarkan, kernel memegang 64 terbaru → 7 pesan tertua terkunci. Ini BATAS yang
# disengaja & didokumentasikan (00-reference/50-workspace/70-p2p/30-doc-fabric.md), bukan bug —
# tapi dipatok di sini supaya kalau angkanya digeser diam-diam, test ini yang berteriak.
[ "$TA" = "64" ] && ok "A membaca 64 pesan terbaru; 7 tertua terkunci sesuai batas" \
  || bad "A membaca $TA pesan — batas kernel/frontend tak lagi 64?"
[ "$(satu $A m70)" = "1" ] && ok "pesan terbaru tetap terbaca (kunci teratas tak ikut terbuang)" \
  || bad "pesan terbaru TAK terbaca — yang terpotong ujung yang salah"

echo
echo "== $LULUS lulus, $GAGAL gagal =="
[ "$GAGAL" -eq 0 ]
