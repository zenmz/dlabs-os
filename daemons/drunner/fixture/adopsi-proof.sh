#!/usr/bin/env bash
# Pembuktian: runner yang mati mendadak tidak menjatuhkan unit di bawahnya, dan
# runner penggantinya MENGADOPSI proses yang masih hidup — bukan menduplikasi,
# bukan pula membunuhnya.
#
# Ini tumpuan seluruh rencana "satu launchd". Begitu tujuh daemon bergantung
# pada satu runner, `kill -9` pada runner itu punya tiga akhir yang mungkin:
# (a) semua ikut mati — lebih buruk daripada keadaan sekarang; (b) semua
# terduplikasi — metricsd kedua berebut port 3030 dan yang kalah crash-loop;
# (c) diadopsi. Hanya (c) yang boleh, dan bedanya tak terlihat dari membaca
# kode: ketiganya sama-sama "runner menyala lagi dan statusnya jalan".
#
# BATAS YANG DINYATAKAN: skrip ini membuktikan adopsi lewat PID yang sama, umur
# proses yang tak ter-reset, dan jumlah proses yang tetap satu. Ia TIDAK
# membuktikan bahwa unit itu tak kehilangan koneksi klien selama runner mati —
# runner memang tak berada di jalur data unit mana pun.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-adopsi}"
R="$DIR/root"; RT="$DIR/rt"

bersih() {
  matikan_runner
  pkill -f "$R/daemons/tidur/tidur" 2>/dev/null
}
trap bersih EXIT

jumlah_tidur() { pgrep -f "$R/daemons/tidur/tidur" 2>/dev/null | wc -l | tr -d ' '; }

siapkan_root "$R"
siapkan_rt "$RT"
unit_json "$R" tidur '{"program":["{SOURCE}/tidur"],"stop_timeout":"5s"}'

echo "== putaran pertama: unit dijalankan runner"
nyalakan_runner "$R" "$RT" || exit 1
"$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" tidur > /dev/null 2>&1
tunggu_status tidur jalan 10 || { echo "   GAGAL tidur tak pernah jalan"; GAGAL=$((GAGAL+1)); }

PID_AWAL=$(pid_unit tidur)
lebih_dari "pid awal" "$PID_AWAL" 0
cek "jumlah proses tidur" "$(jumlah_tidur)" "1"

echo
echo "== runner di-SIGKILL: unit TIDAK boleh ikut mati"
RPID=$RUNNER_PID
kill -9 "$RPID" 2>/dev/null
wait "$RPID" 2>/dev/null
RUNNER_PID=""
sleep 1
if kill -0 "$PID_AWAL" 2>/dev/null; then
  echo "   ok    unit selamat dari matinya runner (pid $PID_AWAL)"
else
  echo "   GAGAL unit ikut mati bersama runner — inilah yang tak boleh terjadi"
  GAGAL=$((GAGAL + 1))
fi

echo
echo "== instans kedua yang buru-buru DITOLAK, tidak menumpuk proses"
# Runner yang di-SIGKILL tak sempat melepas kunci. Yang menggantikannya harus
# KELUAR, bukan menunggu dan bukan pula memaksa: dua runner yang sama-sama
# merasa berhak akan men-spawn salinan kedua tiap unit.
"$BIN" serve --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" \
    --log-dir "$R/storage/logs/drunner" > "$DIR/tolak.log" 2>&1
KODE=$?
cek "exit code instans kedua" "$KODE" "3"
memuat "sebab penolakan disebut" "$(cat "$DIR/tolak.log")" "drunnerd lain sedang berjalan"
cek "jumlah proses tidur tetap" "$(jumlah_tidur)" "1"

echo
echo "== sesudah kunci basi: adopsi, bukan duplikasi"
# Menunggu, bukan menghapus kunci. Menghapusnya di uji berarti menguji jalur
# yang tak pernah dijalani produksi — di sana tak ada yang menghapus apa pun.
sleep 16
nyalakan_runner "$R" "$RT" || exit 1
tunggu_status tidur jalan 10 || { echo "   GAGAL tidur tak jalan sesudah runner kembali"; GAGAL=$((GAGAL+1)); }

PID_SESUDAH=$(pid_unit tidur)
cek "pid SAMA (diadopsi, bukan di-spawn ulang)" "$PID_SESUDAH" "$PID_AWAL"
cek "jumlah proses tidur tetap satu"            "$(jumlah_tidur)" "1"
memuat "adopsi dicatat di log unit" "$(cat "$R/storage/logs/drunner/tidur.log")" "diadopsi"

echo
echo "== KONTROL: catatan yang tak lolos verifikasi TIDAK diadopsi & TIDAK dibunuh"
# Tanpa bagian ini, "adopsi berhasil" juga akan hijau pada implementasi yang
# mengadopsi PID apa pun yang kebetulan masih hidup — dan implementasi seperti
# itu akan mengadopsi (lalu membunuh) proses milik orang lain begitu nomor PID
# didaur ulang sistem.
# Runner di-SIGKILL lagi, BUKAN dihentikan rapi: penghentian rapi ikut
# menghentikan unitnya dan menghapus catatan prosesnya, sehingga tak ada yang
# tersisa untuk disabotase — dan kontrolnya lalu "lulus" tanpa menguji apa pun.
RPID=$RUNNER_PID
kill -9 "$RPID" 2>/dev/null
wait "$RPID" 2>/dev/null
RUNNER_PID=""
sleep 1

SEBELUM=$(sqlite3 "$RT/runner.sqlite" "SELECT mulai_pada FROM proses WHERE slug='tidur';" 2>/dev/null)
if [ -z "$SEBELUM" ]; then
  echo "   GAGAL tak ada catatan proses untuk disabotase — kontrol ini tak menguji apa pun"
  echo "         (sqlite3 ada? catatan terhapus? periksa dulu sebelum percaya hasil di atas)"
  GAGAL=$((GAGAL + 1))
  ringkas_hasil
fi

sqlite3 "$RT/runner.sqlite" \
  "UPDATE proses SET mulai_pada = 'Thu Jan  1 00:00:00 1970' WHERE slug = 'tidur';" 2>/dev/null
cek "waktu start dipalsukan" \
  "$(sqlite3 "$RT/runner.sqlite" "SELECT mulai_pada FROM proses WHERE slug='tidur';" 2>/dev/null)" \
  "Thu Jan  1 00:00:00 1970"

sleep 16
nyalakan_runner "$R" "$RT" || exit 1
tunggu_status tidur jalan 10 || { echo "   GAGAL tidur tak jalan"; GAGAL=$((GAGAL+1)); }

PID_KONTROL=$(pid_unit tidur)
if [ "$PID_KONTROL" = "$PID_AWAL" ]; then
  echo "   GAGAL pid $PID_KONTROL diadopsi padahal verifikasinya harus gagal"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    pid berbeda ($PID_KONTROL != $PID_AWAL) — catatan busuk tidak diadopsi"
fi
if kill -0 "$PID_AWAL" 2>/dev/null; then
  echo "   ok    proses lama TIDAK dibunuh (pid $PID_AWAL) — runner tak menembak yang bukan miliknya"
else
  echo "   GAGAL proses lama dibunuh padahal runner tak bisa membuktikan itu miliknya"
  GAGAL=$((GAGAL + 1))
fi
memuat "catatan yang dibuang dilaporkan" "$(cat "$RT/serve.log")" "catatan proses dibuang"

kill -9 "$PID_AWAL" 2>/dev/null

ringkas_hasil
