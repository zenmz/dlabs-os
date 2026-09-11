#!/usr/bin/env bash
# Pembuktian: menghentikan unit berarti menghentikan SELURUH pohon prosesnya,
# dan unit yang mengabaikan SIGTERM tetap berhenti — tidak menggantung.
#
# Kenapa ini yang pertama dibuktikan: bentuk yang berbahaya bukan karangan.
# Manifest ai-chat di repo ini menjalankan /bin/sh -c "rm -f …; exec …", dan
# proses per-project DWebEnv dibungkus /bin/zsh -lc '<nvm init>; …'. Membunuh
# PID pembungkusnya meninggalkan anaknya hidup — masih memegang port atau
# socket — dan spawn berikutnya gagal bind. Gejalanya terbaca seperti "daemon
# ini rusak", bukan seperti "yang lama belum mati".

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-stopgroup}"
R="$DIR/root"; RT="$DIR/rt"
PENANDA=DRUNNER_ANAK_PENANDA

bersih() { matikan_runner; pkill -f "$PENANDA" 2>/dev/null; }
trap bersih EXIT

anak_hidup() { pgrep -f "$PENANDA" 2>/dev/null | wc -l | tr -d ' '; }

siapkan_root "$R"
siapkan_rt "$RT"
unit_json "$R" beranak '{"program":["{SOURCE}/beranak"],"stop_timeout":"5s"}'
unit_json "$R" bandel  '{"program":["{SOURCE}/bandel"],"stop_timeout":"3s"}'

echo "== KONTROL: fixture-nya memang berbahaya"
# Tanpa bagian ini, "anak ikut mati" bisa saja lulus karena anaknya memang tak
# pernah selamat dari kematian induknya — dan yang teruji lalu bukan penjaganya.
pkill -f "$PENANDA" 2>/dev/null; sleep 0.3
"$R/daemons/beranak/beranak" > "$DIR/kontrol.log" 2>&1 &
KONTROL=$!
sleep 1
cek "anak hidup sesudah induk kontrol menyala" "$(anak_hidup)" "1"
kill -TERM "$KONTROL" 2>/dev/null
wait "$KONTROL" 2>/dev/null
sleep 0.5
cek "anak MASIH hidup sesudah induk saja di-TERM (inilah bahayanya)" "$(anak_hidup)" "1"
pkill -f "$PENANDA" 2>/dev/null; sleep 0.3
cek "anak kontrol dibersihkan" "$(anak_hidup)" "0"

echo
echo "== runner: anak ikut mati"
nyalakan_runner "$R" "$RT" || exit 1
"$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" beranak > "$DIR/ambil.log" 2>&1
tunggu_status beranak jalan 10 || { echo "   GAGAL beranak tak pernah jalan"; cat "$DIR/ambil.log"; GAGAL=$((GAGAL+1)); }
sleep 1
cek "anak hidup selagi unit jalan" "$(anak_hidup)" "1"

api POST "/units/beranak/stop" > /dev/null
sleep 1
cek "status sesudah stop" "$(status_unit beranak)" "dimatikan"
cek "anak IKUT MATI sesudah unit dihentikan" "$(anak_hidup)" "0"

echo
echo "== unit bandel: naik ke SIGKILL, tidak menggantung"
"$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" bandel > /dev/null 2>&1
tunggu_status bandel jalan 10 || { echo "   GAGAL bandel tak pernah jalan"; GAGAL=$((GAGAL+1)); }
PID_BANDEL=$(pid_unit bandel)
lebih_dari "pid bandel" "$PID_BANDEL" 0

MULAI=$(date +%s)
api POST "/units/bandel/stop" > /dev/null
SELESAI=$(date +%s)
LAMA=$((SELESAI - MULAI))

# Dua sisi, dan keduanya perlu: terlalu cepat berarti eskalasinya tak pernah
# menunggu sinyal halus bekerja; terlalu lama berarti ia menggantung.
lebih_dari "lama berhenti (detik)" "$LAMA" 2
kurang_dari "lama berhenti (detik)" "$LAMA" 15

sleep 0.5
if kill -0 "$PID_BANDEL" 2>/dev/null; then
  echo "   GAGAL proses bandel $PID_BANDEL MASIH hidup sesudah stop"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    proses bandel benar-benar hilang"
fi

LOGB=$(cat "$R/storage/logs/drunner/bandel-error.log" 2>/dev/null)
memuat "eskalasi ke SIGKILL dicatat, bukan didiamkan" "$LOGB" "SIGKILL"

ringkas_hasil
