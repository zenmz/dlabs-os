#!/usr/bin/env bash
# Pembuktian: probe yang jaraknya MUSTAHIL tidak dipakai untuk membunuh unit.
#
# Kejadian yang melahirkannya nyata. `metrics` direstart 23 kali dalam 24 jam,
# semuanya bersebab "context deadline exceeded" atas endpoint yang menjawab
# dalam 0,5 ms. Jarak antar-restart di riwayat: 32.652 dan 40.348 detik —
# panjang mesin tidur semalam. Yang gagal bukan daemonnya, melainkan
# pengukurannya: runner membaca hasil probe yang dibuat oleh proses yang beku.
#
# CARA MENIRUKANNYA DI SINI: `kill -STOP` ke runner DAN unitnya, lalu `CONT`.
#
# APA YANG TIDAK DITIRUKAN — dan karena itu tidak dibuktikan skrip ini:
#
#   | hal                      | kill -STOP        | sleep macOS sungguhan   |
#   |--------------------------|-------------------|-------------------------|
#   | jam dinding maju         | ya                | ya                      |
#   | jam monotonik            | IKUT maju         | berhenti                |
#   | stack jaringan           | utuh              | diruntuhkan             |
#   | koneksi idle di pool     | tetap sah         | jadi bangkai            |
#   | jam dinding di-step NTP  | tidak             | bisa                    |
#
# Baris kedua itulah alasan keputusannya TIDAK boleh bersandar pada divergensi
# dinding-vs-monotonik: predikat seperti itu tak akan pernah bisa dibuktikan di
# sini. Baris keempat ditangani DisableKeepAlives di sehat/sehat.go, yang juga
# tak dibuktikan skrip mana pun dan dinyatakan begitu.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-lompat}"
R="$DIR/root"; RT="$DIR/rt"

# CONT sebelum apa pun: SIGTERM ke proses yang masih STOP tak pernah terkirim,
# dan skripnya akan menggantung di `wait` sampai ada yang membunuhnya tangan.
bersihkan() {
  kill -CONT "${RUNNER_PID:-0}" 2>/dev/null
  pkill -CONT -f "$R/daemons/" 2>/dev/null
  matikan_runner
  pkill -f "$R/daemons/" 2>/dev/null
}
trap bersihkan EXIT

siapkan_root "$R"
siapkan_rt "$RT"

klon_buntu() {
  mkdir -p "$R/daemons/$1"
  cp "$R/daemons/buntu/buntu" "$R/daemons/$1/$1"
  cp "$R/daemons/buntu/buntu.py" "$R/daemons/$1/buntu.py"
  chmod +x "$R/daemons/$1/$1"
}

# health type HTTP, bukan TCP. Socket yang sedang listen tetap menyelesaikan
# handshake TCP walau prosesnya di-STOP (backlog dikerjakan kernel), jadi probe
# TCP akan SUKSES selama pembekuan dan skrip ini tak menguji apa pun.
#
# failures: 1 juga disengaja. Dengan ambang bawaan 3, hijau-nya skrip ini akan
# berarti "ambangnya bekerja", bukan "detektor lompatannya bekerja" — persis
# kekeliruan yang dicatat CLAUDE.md §2b.
unit_lompat() {
  local slug="$1" port="$2" sehat_detik="$3"
  klon_buntu "$slug"
  unit_json "$R" "$slug" "$(cat <<JSON
{
  "program":["{SOURCE}/$slug"],
  "env":{"BUNTU_PORT":"$port","BUNTU_SEHAT_DETIK":"$sehat_detik"},
  "restart":"always",
  "backoff":{"min":"200ms","max":"400ms","factor":1},
  "crashloop":{"restarts":500,"window":"60s"},
  "health":{"type":"http","url":"http://127.0.0.1:$port/healthz",
            "interval":"2s","timeout":"1s","grace":"6s","on_fail":"restart","failures":1}
}
JSON
)"
}

# lompat melayani sepanjang uji; satu-satunya kegagalannya adalah yang diukur
# saat beku.
unit_lompat lompat "$((PORT_BUNTU + 10))" 3600

# KONTROL PEMBANDING: ikut dibekukan, ikut diampuni, tapi benar-benar berhenti
# menjawab jauh SESUDAH semuanya reda. Ia HARUS direstart.
#
# Tanpa kontrol ini, implementasi yang sekadar mematikan health check untuk
# selamanya sesudah lompatan pertama akan hijau sempurna — dan cacat seperti itu
# tak menimbulkan satu galat pun, cuma daemon buntu yang tak pernah dipulihkan.
unit_lompat lompat-mati "$((PORT_BUNTU + 11))" 32

for u in lompat lompat-mati; do
  "$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" "$u" > /dev/null 2>&1
done
nyalakan_runner "$R" "$RT" || exit 1

echo "== kedua unit sehat dulu"
tunggu_status lompat jalan 20 || { echo "   GAGAL lompat tak pernah jalan"; GAGAL=$((GAGAL+1)); }
tunggu_status lompat-mati jalan 20 || { echo "   GAGAL lompat-mati tak pernah jalan"; GAGAL=$((GAGAL+1)); }
PID_L=$(pid_unit lompat)
PID_M=$(pid_unit lompat-mati)
lebih_dari "pid lompat" "$PID_L" 0

echo
echo "== membekukan runner DAN unitnya 12 detik"
# Runner di-CONT lebih dulu supaya ia sempat memprobe unit yang masih beku:
# galatnya jadi "context deadline exceeded", persis bentuk yang muncul di
# produksi. Unit menyusul di dalam tenggang 6 detik yang dipasang ulang runner
# sesudah lompatan, sehingga probe berikutnya menemukannya sudah menjawab lagi.
kill -STOP "$RUNNER_PID" "$PID_L" "$PID_M"
sleep 12
kill -CONT "$RUNNER_PID"
sleep 2
kill -CONT "$PID_L" "$PID_M"
sleep 8

echo
echo "== unit yang sehat tidak dibunuh oleh probe yang jaraknya mustahil"
cek "lompat tak pernah dijalankan ulang" "$(restart_unit lompat)" "0"
cek "pid lompat tak berubah" "$(pid_unit lompat)" "$PID_L"
cek "lompat kembali dinyatakan sehat" "$(status_unit lompat)" "jalan"

# Bukti bahwa yang menyelamatkannya memang detektor lompatan, bukan kebetulan
# tak ada satu pun probe yang gagal. Dengan failures:1, kegagalan yang tak
# diampuni PASTI membunuhnya.
LOG_L=$(cat "$R/storage/logs/drunner/lompat-error.log" 2>/dev/null)
memuat "probe yang jaraknya mustahil dilewati" "$LOG_L" "DILEWATI"
memuat "angka jaraknya ikut dicatat" "$LOG_L" "jadwal 2s"

echo
echo "== KONTROL: pengampunan berbatas — unit yang benar-benar buntu tetap dipulihkan"
# lompat-mati berhenti menjawab pada detik ke-32, jauh sesudah tenggang 6 detik
# yang dipasang ulang berakhir.
for _ in $(seq 1 40); do
  [ "$(restart_unit lompat-mati)" != "0" ] && break
  sleep 1
done
lebih_dari "lompat-mati dijalankan ulang" "$(restart_unit lompat-mati)" "0"
LOG_M=$(cat "$R/storage/logs/drunner/lompat-mati-error.log" 2>/dev/null)
memuat "sebabnya health, bukan proses mati" "$LOG_M" "masih hidup"

ringkas_hasil
