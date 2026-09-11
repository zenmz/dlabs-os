#!/usr/bin/env bash
# Pembuktian `terowongand` — biner terowongan-saja untuk mesin yang tak boleh membawa
# DLabsOS (runner jauh DMigrasi, `plugins/DMigrasi/docs/19-runner-jauh.md`).
#
# Ia menjalankan DELAPAN asersi yang sama dengan `stream-proof.sh` di atas biner yang
# berbeda. Itu bukan penggandaan sia-sia: kedua biner memuat crate `terowongan` yang
# SAMA, dan yang diuji di sini justru bahwa keduanya benar-benar memakainya — pagar yang
# cuma berlaku di satu dari dua build adalah bentuk kegagalan yang paling sulit dilihat,
# karena `/streams` keduanya terbaca serupa.
#
# Dua bagian terakhir yang tak ada di `stream-proof.sh`:
#   9.  `lapisan` yang dilaporkan kedua biner harus BERBEDA. p2pd punya direktori kontak,
#       terowongand tidak; kalau keduanya melaporkan hal yang sama, salah satunya
#       berbohong tentang pagar yang benar-benar berlaku padanya.
#   10. Di sini gerbang kontak memang TIDAK ADA sama sekali — tak satu pun kontak
#       didaftarkan, tak ada endpoint untuk mendaftarkannya. Bagian 4 karena itu
#       membuktikan sesuatu yang `stream-proof.sh` tak bisa buktikan: yang menahan peer
#       asing adalah daftar `peers`, sendirian.
#
# Batas yang dinyatakan, supaya tak ada yang bersandar pada jaminan yang tak diuji:
#   - Ketiga daemon di SATU mesin. NAT, relay, dan hole-punch tak tersentuh.
#   - Yang dibuktikan mekanismenya, bukan perilakunya di jaringan sungguhan. Untuk itu
#     ada `.dlabs/docker/dmigrasi-remote-e2e.sh`.
#   - Pemasangan (image, compose, volume) tak disentuh; itu
#     `plugins/DMigrasi/daemon/dmigrasi/worker-jauh/docker-proof.sh`.
#
# Cara membuktikan skrip ini bisa MERAH (wajib setiap kali gerbangnya disentuh):
#   di terowongan/src/lib.rs, longgarkan pemeriksaan daftar peers jadi selalu lolos, lalu
#   jalankan ulang. Bagian 4 & 6 HARUS gagal — DAN `stream-proof.sh` juga harus gagal.
#   Kalau cuma salah satu yang memerah, kedua biner tak benar-benar memakai kode yang
#   sama, dan itulah yang skrip ini ada untuk mencegahnya.
set -uo pipefail

AKAR="$(cd "$(dirname "$0")/../../.." && pwd)"
KERJA="${KERJA:-/tmp/terowongan-proof}"
BIN="$AKAR/daemons/p2p/target/debug/terowongand"
BIN_P2PD="$AKAR/daemons/p2p/target/debug/p2pd"
ASAL_PY="$AKAR/daemons/p2p/fixture/asal.py"

PORT_ASAL=3169        # server asal, hanya loopback mesin "tujuan"
HTTP_A=3161; HTTP_B=3162; HTTP_C=3163
HTTP_P2PD=3165        # p2pd polos, dipakai HANYA sebagai pembanding `lapisan`
T_PANEL=3171          # A → B, nama `panel`    (sah)
T_CURI=3172           # A → B, nama `curi`     (nama tak di-expose)
T_C_PANEL=3173        # C → B, nama `panel`    (C tak ada di daftar peers)
T_C_KHUSUS=3174       # C → B, nama `khusus-c` (sah)

GAGAL=0
ok()    { echo "   ok    $1"; }
gagal() { echo "   GAGAL $1"; GAGAL=$((GAGAL + 1)); }
cek()   { if [ "$2" = "$3" ]; then ok "$1 = $2"; else gagal "$1 = $2 (seharusnya $3)"; fi; }

bersih() {
  for p in "${PID[@]:-}"; do [ -n "$p" ] && kill "$p" 2>/dev/null; done
  wait 2>/dev/null
}
trap bersih EXIT
PID=()

# ── build (exit code DIPERIKSA: build gagal meninggalkan binary lama yang lulus) ────────
echo "== build terowongand + p2pd"
if ! (cd "$AKAR/daemons/p2p" && cargo build -p terowongand -p p2pd 2>&1 | tail -3); then
  echo "   build GAGAL — berhenti (menjalankan binary lama = pembuktian palsu)"; exit 1
fi
[ -x "$BIN" ] || { echo "   $BIN tak ada"; exit 1; }
[ -x "$BIN_P2PD" ] || { echo "   $BIN_P2PD tak ada"; exit 1; }

rm -rf "$KERJA"; mkdir -p "$KERJA"/{a,b,c,p}
for d in a b c p; do echo '{}' > "$KERJA/$d/config.json"; echo '{}' > "$KERJA/$d/streams.json"; done

nyalakan() { # $1=huruf $2=port http
  "$BIN" --addr "127.0.0.1:$2" --identity "$KERJA/$1/identity.key" \
    --config "$KERJA/$1/config.json" > "$KERJA/$1/log" 2>&1 &
  PID+=("$!")
}
matikan() { # $1=port http — cari pid yang mendengar di sana
  local pid; pid=$(lsof -ti tcp:"$1" -s tcp:LISTEN 2>/dev/null | head -1)
  if [ -n "$pid" ]; then kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null; fi
  while lsof -ti tcp:"$1" -s tcp:LISTEN >/dev/null 2>&1; do sleep 0.2; done
}
tunggu_http() { # $1=url $2=detik
  local n=0
  while [ $n -lt "${2:-20}" ]; do
    curl -sf --max-time 2 "$1" >/dev/null 2>&1 && return 0
    sleep 1; n=$((n + 1))
  done
  return 1
}
id_dari() { curl -s "http://127.0.0.1:$1/identity" | python3 -c 'import sys,json;print(json.load(sys.stdin)["endpoint_id"])'; }

echo "== nyalakan server asal + tiga terowongand (putaran identitas)"
python3 "$ASAL_PY" "$PORT_ASAL" & PID+=("$!")
tunggu_http "http://127.0.0.1:$PORT_ASAL/halo" 10 || { echo "server asal tak menyala"; exit 1; }

nyalakan a "$HTTP_A"; nyalakan b "$HTTP_B"; nyalakan c "$HTTP_C"
for p in "$HTTP_A" "$HTTP_B" "$HTTP_C"; do
  tunggu_http "http://127.0.0.1:$p/healthz" 30 || { echo "terowongand :$p tak menyala"; exit 1; }
done
ID_A=$(id_dari "$HTTP_A"); ID_B=$(id_dari "$HTTP_B"); ID_C=$(id_dari "$HTTP_C")
echo "   A=$ID_A"; echo "   B=$ID_B"; echo "   C=$ID_C"

# Tak ada pendaftaran kontak di sini — dan tak bisa ada: biner ini tak punya direktori
# kontak maupun endpoint untuk mengisinya. Itu justru yang membuat bagian 4 bermakna.

echo "== tulis streams.json lalu nyalakan ulang (config dimuat saat boot)"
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
PID=("${PID[0]}")   # sisakan server asal
nyalakan a "$HTTP_A"; nyalakan b "$HTTP_B"; nyalakan c "$HTTP_C"
for p in "$HTTP_A" "$HTTP_B" "$HTTP_C"; do
  tunggu_http "http://127.0.0.1:$p/healthz" 30 || { echo "terowongand :$p tak menyala ulang"; exit 1; }
done

# Identitas WAJIB bertahan melewati restart — kalau tidak, streams.json yang baru ditulis
# menyebut peer yang sudah tak ada, dan seluruh asersi di bawah memerah karena alasan
# yang sama sekali bukan pagarnya.
echo
echo "== 0. identitas bertahan melewati restart"
cek "A tetap" "$(id_dari "$HTTP_A")" "$ID_A"
cek "B tetap" "$(id_dari "$HTTP_B")" "$ID_B"

echo "== 1. byte melintas: GET lewat terowongan = GET langsung"
ISI=$(curl -s --max-time 20 "http://127.0.0.1:$T_PANEL/halo")
cek "isi lewat terowongan" "$ISI" "$(curl -s "http://127.0.0.1:$PORT_ASAL/halo")"

echo "== 2. arah balik tetap hidup sesudah permintaan habis (jalur SSE)"
MULAI=$(date +%s)
BARIS=$(curl -s --max-time 20 "http://127.0.0.1:$T_PANEL/aliran" | grep -c . )
LAMA=$(( $(date +%s) - MULAI ))
cek "baris aliran diterima" "$BARIS" "10"
if [ "$LAMA" -ge 2 ]; then ok "aliran berlangsung ${LAMA}s (≥ 2)"
else gagal "aliran cuma ${LAMA}s — arah balik ikut tertutup?"; fi

echo "== 3. muatan besar utuh"
MD5=$(curl -s --max-time 60 "http://127.0.0.1:$T_PANEL/besar" | md5 -q 2>/dev/null || \
      curl -s --max-time 60 "http://127.0.0.1:$T_PANEL/besar" | md5sum | cut -d' ' -f1)
cek "md5 5 MiB" "$MD5" "$(curl -s "http://127.0.0.1:$PORT_ASAL/besar" | (md5 -q 2>/dev/null || md5sum | cut -d' ' -f1))"

echo "== 4. peer di luar daftar DITOLAK — tanpa gerbang kontak sama sekali"
if curl -sf --max-time 15 "http://127.0.0.1:$T_C_PANEL/halo" >/dev/null 2>&1; then
  gagal "C TEMBUS di entri panel — daftar peers tak menahan apa pun"
else ok "C ditolak di entri panel"; fi

echo "== 5. kontrol pembanding: C SAH lewat entrinya sendiri"
ISI_C=$(curl -s --max-time 20 "http://127.0.0.1:$T_C_KHUSUS/halo")
cek "isi lewat entri milik C" "$ISI_C" "$(curl -s "http://127.0.0.1:$PORT_ASAL/halo")"

echo "== 6. nama yang tak di-expose DITOLAK (A minta curi)"
if curl -sf --max-time 15 "http://127.0.0.1:$T_CURI/halo" >/dev/null 2>&1; then
  gagal "nama curi TEMBUS"
else ok "nama curi ditolak"; fi

echo "== 7. /streams melaporkan pagar & cacat config"
S=$(curl -s "http://127.0.0.1:$HTTP_B/streams")
cek "entri expose yang berlaku" "$(echo "$S" | python3 -c 'import sys,json;print(len(json.load(sys.stdin)["expose"]))')" "2"
cek "entri config ditolak" "$(echo "$S" | python3 -c 'import sys,json;print(len(json.load(sys.stdin)["ditolak_saat_muat"]))')" "1"
if echo "$S" | python3 -c 'import sys,json;sys.exit(0 if "loopback" in json.load(sys.stdin)["ditolak_saat_muat"][0]["alasan"] else 1)'; then
  ok "alasan cacat menyebut loopback"
else gagal "alasan cacat tak menyebut loopback"; fi
ALASAN=$(echo "$S" | python3 -c 'import sys,json;print(" | ".join(t["alasan"] for t in json.load(sys.stdin)["tolakan_terakhir"]))')
if [ -n "$ALASAN" ]; then ok "tolakan tercatat: $ALASAN"; else gagal "tolakan tak tercatat"; fi

echo "== 8. byte terhitung, bukan diklaim"
BYTE=$(echo "$S" | python3 -c 'import sys,json;print(sum(e["byte_dari_tujuan"] for e in json.load(sys.stdin)["expose"]))')
if [ "$BYTE" -gt 5000000 ]; then ok "byte_dari_tujuan = $BYTE (> 5 MB)"
else gagal "byte_dari_tujuan = $BYTE"; fi

echo "== 9. lapisan pagar yang dilaporkan BERBEDA dari p2pd"
LAP_T=$(echo "$S" | python3 -c 'import sys,json;print(",".join(json.load(sys.stdin)["lapisan"]))')
cek "lapisan terowongand" "$LAP_T" "peers"

"$BIN_P2PD" --addr "127.0.0.1:$HTTP_P2PD" --identity "$KERJA/p/identity.key" \
  --config "$KERJA/p/config.json" > "$KERJA/p/log" 2>&1 &
PID+=("$!")
if tunggu_http "http://127.0.0.1:$HTTP_P2PD/healthz" 30; then
  LAP_P=$(curl -s "http://127.0.0.1:$HTTP_P2PD/streams" | python3 -c 'import sys,json;print(",".join(json.load(sys.stdin)["lapisan"]))')
  cek "lapisan p2pd" "$LAP_P" "peers,kontak"
  if [ "$LAP_P" != "$LAP_T" ]; then ok "dua biner menyatakan pagar yang berbeda"
  else gagal "kedua biner melaporkan lapisan yang sama — salah satunya berbohong"; fi
else
  gagal "p2pd pembanding tak menyala — bagian 9 tak menguji apa pun"
fi

echo
if [ "$GAGAL" -eq 0 ]; then echo "SEMUA HIJAU"; else echo "$GAGAL ASERSI GAGAL"; exit 1; fi
