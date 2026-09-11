#!/usr/bin/env bash
# Pembuktian pipa `stream` (terowongan byte berpagar) — tiga p2pd polos di satu mesin.
#
# Yang dijaga di sini BUKAN "curl lewat terowongan menjawab 200". Terowongan yang salah
# pagarnya juga menjawab 200 — untuk semua orang. Karena itu tiap bagian yang menuntut
# PENOLAKAN berpasangan dengan bagian yang menuntut KEBERHASILAN lewat daemon yang sama:
# tanpa pasangan itu, "ditolak" tak bisa dibedakan dari "terowongannya memang tak jalan".
#
# Batas yang dinyatakan, supaya tak ada yang bersandar pada jaminan yang tak diuji:
#   - Ketiga daemon di SATU mesin. Yang terbukti mekanismenya (gerbang, dua arah, byte
#     utuh), BUKAN perilakunya di jaringan sungguhan — NAT, relay, dan hole-punch tak
#     tersentuh sama sekali.
#   - Gerbang KONTAK tidak diuji, dan tak bisa diuji di sini: jembatan mDNS menjadikan
#     tetangga LAN kontak dikenal dengan sendirinya. Yang diuji daftar `peers`, dan itu
#     memang lapisan yang menahan beban.
#
# Cara membuktikan skrip ini bisa MERAH (wajib dilakukan setiap kali gerbangnya disentuh):
#   di src/stream.rs, longgarkan satu gerbang — mis. ubah pemeriksaan daftar peers jadi
#   selalu lolos — lalu jalankan ulang. Bagian 4 & 6 HARUS gagal. Kalau tetap hijau,
#   yang dijalankan binary lama: build di bawah memeriksa exit code justru karena
#   kesalahan itu pernah terjadi di repo ini.
set -uo pipefail

AKAR="$(cd "$(dirname "$0")/../../.." && pwd)"
KERJA="${KERJA:-/tmp/p2p-stream-proof}"
BIN="$AKAR/daemons/p2p/target/debug/p2pd"
ASAL_PY="$AKAR/daemons/p2p/fixture/asal.py"

PORT_ASAL=3149        # server asal, hanya loopback mesin "tujuan"
HTTP_A=3141; HTTP_B=3142; HTTP_C=3143
T_PANEL=3151          # A → B, nama `panel`   (sah)
T_CURI=3152           # A → B, nama `curi`    (nama tak di-expose)
T_C_PANEL=3153        # C → B, nama `panel`   (C tak ada di daftar peers)
T_C_KHUSUS=3154       # C → B, nama `khusus-c` (sah)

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
echo "== build p2pd"
if ! (cd "$AKAR/daemons/p2p" && cargo build 2>&1 | tail -3); then
  echo "   build GAGAL — berhenti (menjalankan binary lama = pembuktian palsu)"; exit 1
fi
[ -x "$BIN" ] || { echo "   $BIN tak ada"; exit 1; }

rm -rf "$KERJA"; mkdir -p "$KERJA"/{a,b,c}
for d in a b c; do echo '{}' > "$KERJA/$d/config.json"; echo '{}' > "$KERJA/$d/streams.json"; done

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

echo "== nyalakan server asal + tiga p2pd (putaran identitas)"
python3 "$ASAL_PY" "$PORT_ASAL" & PID+=("$!")
tunggu_http "http://127.0.0.1:$PORT_ASAL/halo" 10 || { echo "server asal tak menyala"; exit 1; }

nyalakan a "$HTTP_A"; nyalakan b "$HTTP_B"; nyalakan c "$HTTP_C"
for p in "$HTTP_A" "$HTTP_B" "$HTTP_C"; do
  tunggu_http "http://127.0.0.1:$p/healthz" 30 || { echo "p2pd :$p tak menyala"; exit 1; }
done
ID_A=$(curl -s "http://127.0.0.1:$HTTP_A/identity" | python3 -c 'import sys,json;print(json.load(sys.stdin)["endpoint_id"])')
ID_B=$(curl -s "http://127.0.0.1:$HTTP_B/identity" | python3 -c 'import sys,json;print(json.load(sys.stdin)["endpoint_id"])')
ID_C=$(curl -s "http://127.0.0.1:$HTTP_C/identity" | python3 -c 'import sys,json;print(json.load(sys.stdin)["endpoint_id"])')
echo "   A=$ID_A"; echo "   B=$ID_B"; echo "   C=$ID_C"

# Kontak: B harus mengenal A & C (gerbang kontak sisi tujuan).
for id in "$ID_A" "$ID_C"; do
  curl -s -X POST "http://127.0.0.1:$HTTP_B/crdt/contacts" \
    -H 'content-type: application/json' -d "{\"endpoint_id\":\"$id\"}" >/dev/null
done
curl -s -X POST "http://127.0.0.1:$HTTP_A/crdt/contacts" -H 'content-type: application/json' \
  -d "{\"endpoint_id\":\"$ID_B\"}" >/dev/null
curl -s -X POST "http://127.0.0.1:$HTTP_C/crdt/contacts" -H 'content-type: application/json' \
  -d "{\"endpoint_id\":\"$ID_B\"}" >/dev/null

echo "== tulis streams.json lalu nyalakan ulang (config dimuat saat boot)"
# Sisi tujuan: `panel` hanya untuk A, `khusus-c` hanya untuk C. Satu entri sengaja CACAT
# (alamat non-loopback) untuk membuktikan ia ditolak TANPA menjatuhkan yang sehat.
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
  tunggu_http "http://127.0.0.1:$p/healthz" 30 || { echo "p2pd :$p tak menyala ulang"; exit 1; }
done

echo
echo "== 1. byte melintas: GET lewat terowongan = GET langsung"
LANGSUNG=$(curl -s "http://127.0.0.1:$PORT_ASAL/halo")
tunggu_http "http://127.0.0.1:$T_PANEL/halo" 40 >/dev/null
LEWAT=$(curl -s --max-time 20 "http://127.0.0.1:$T_PANEL/halo")
cek "isi lewat terowongan" "$LEWAT" "$LANGSUNG"

echo "== 2. arah balik tetap hidup sesudah permintaan habis (jalur SSE)"
MULAI=$(date +%s)
BARIS=$(curl -s --max-time 30 "http://127.0.0.1:$T_PANEL/aliran" | grep -c '^data:')
DURASI=$(( $(date +%s) - MULAI ))
cek "baris aliran diterima" "$BARIS" "10"
# Kalau penyalinan menutup kedua arah begitu satu arah EOF, jawabannya putus di detik
# pertama — jumlah barisnya kurang DAN durasinya nyaris nol. Dua-duanya diasersi.
if [ "$DURASI" -ge 2 ]; then ok "aliran berlangsung ${DURASI}s (≥ 2)"; else gagal "aliran cuma ${DURASI}s — arah balik ikut tertutup?"; fi

echo "== 3. muatan besar utuh"
MD5_ASAL=$(python3 "$ASAL_PY" --md5-besar)
MD5_LEWAT=$(curl -s --max-time 60 "http://127.0.0.1:$T_PANEL/besar" | md5 -q 2>/dev/null || \
            curl -s --max-time 60 "http://127.0.0.1:$T_PANEL/besar" | md5sum | cut -d' ' -f1)
cek "md5 5 MiB" "$MD5_LEWAT" "$MD5_ASAL"

echo '== 4. peer di luar daftar DITOLAK (C minta panel)'
if curl -sf --max-time 15 "http://127.0.0.1:$T_C_PANEL/halo" >/dev/null 2>&1; then
  gagal "C menembus entri yang bukan miliknya"
else
  ok "C ditolak di entri panel"
fi

echo "== 5. kontrol pembanding: C SAH lewat entrinya sendiri"
tunggu_http "http://127.0.0.1:$T_C_KHUSUS/halo" 40 >/dev/null
LEWAT_C=$(curl -s --max-time 20 "http://127.0.0.1:$T_C_KHUSUS/halo")
cek "isi lewat entri milik C" "$LEWAT_C" "$LANGSUNG"

echo '== 6. nama yang tak di-expose DITOLAK (A minta curi)'
if curl -sf --max-time 15 "http://127.0.0.1:$T_CURI/halo" >/dev/null 2>&1; then
  gagal "nama yang tak di-expose ternyata dilayani"
else
  ok "nama curi ditolak"
fi

echo "== 7. /streams melaporkan pagar & cacat config"
S=$(curl -s "http://127.0.0.1:$HTTP_B/streams")
CACAT=$(echo "$S" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(len(d["ditolak_saat_muat"]))')
ALASAN_CACAT=$(echo "$S" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(d["ditolak_saat_muat"][0]["alasan"] if d["ditolak_saat_muat"] else "")')
TOLAKAN=$(echo "$S" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(len(d["tolakan_terakhir"]))')
ALASAN=$(echo "$S" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(" | ".join(t["alasan"] for t in d["tolakan_terakhir"]))')
EXPOSE=$(echo "$S" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(len(d["expose"]))')
cek "entri expose yang berlaku" "$EXPOSE" "2"
cek "entri config ditolak" "$CACAT" "1"
case "$ALASAN_CACAT" in *loopback*) ok "alasan cacat menyebut loopback" ;; *) gagal "alasan cacat: $ALASAN_CACAT" ;; esac
if [ "$TOLAKAN" -ge 2 ]; then ok "tolakan tercatat ($TOLAKAN): $ALASAN"; else gagal "tolakan tercatat $TOLAKAN (seharusnya ≥ 2)"; fi

echo "== 8. byte terhitung, bukan diklaim"
BYTE=$(echo "$S" | python3 -c '
import sys,json
d=json.load(sys.stdin)
p=[e for e in d["expose"] if e["nama"]=="panel"][0]
print(p["byte_dari_tujuan"])')
# 5 MiB sudah lewat; angka di bawah itu berarti penghitungnya tak menghitung jalur nyata.
if [ "$BYTE" -gt 5000000 ]; then ok "byte_dari_tujuan = $BYTE (> 5 MB)"; else gagal "byte_dari_tujuan = $BYTE"; fi

echo
if [ "$GAGAL" -eq 0 ]; then echo "SEMUA HIJAU"; else echo "$GAGAL ASERSI GAGAL"; fi
exit "$GAGAL"
