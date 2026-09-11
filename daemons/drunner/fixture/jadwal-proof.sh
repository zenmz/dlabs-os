#!/usr/bin/env bash
#
# KLAIM: unit `type: oneshot` benar-benar dijalankan menurut `schedule`-nya,
# kebijakan `overlap` benar-benar mengatur tumpang-tindih, `timeout` benar-benar
# membunuh run yang buntu BESERTA anaknya, dan tak satu pun dari itu menyeret
# kebijakan restart milik unit service.
#
# KENAPA PEMBUKTIANNYA TIDAK SEPELE. Hampir tiap klaim di atas punya kembaran
# yang hijau karena alasan yang salah:
#
#   - "menyala berulang" hijau juga kalau unitnya dijalankan seperti service
#     dan direstart terus-menerus oleh kebijakan restart. Kontrolnya: unit
#     oneshot yang selesai tidak boleh menyala lagi sampai jadwalnya tiba,
#     dan unit service kembarannya HARUS menyala lagi seketika.
#   - "overlap=skip melewatkan run" hijau juga kalau penjadwalnya memang tak
#     pernah memicu apa pun. Kontrolnya: kembaran overlap=parallel dengan
#     jadwal dan durasi yang sama harus menghasilkan JAUH lebih banyak run.
#   - "timeout membunuh run buntu" hijau juga kalau anaknya memang tak pernah
#     selamat dari kematian induknya — sama seperti stop-group-proof.sh, yang
#     dibuktikan lebih dulu adalah bahwa fixture-nya memang berbahaya.
#
# YANG TIDAK BISA DIBUKTIKAN DI SINI, dan karena itu ada di jadwal/jadwal_test.go:
# penekanan tick yang tertinggal selama mesin tidur. `kill -STOP` membekukan
# proses tanpa membekukan jam dinding, jadi ia bukan tiruan mesin tidur, dan
# skrip yang berpura-pura membuktikannya akan hijau tanpa menguji apa pun.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-jadwal}"
R="$DIR/root"; RT="$DIR/rt"
H="$DIR/hitung"

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"; siapkan_rt "$RT"
rm -rf "$H"; mkdir -p "$H"

# Semua unit memakai program yang sama; yang berbeda cuma kebijakannya. Itu
# disengaja: perbedaan perilaku yang terukur di bawah harus berasal dari
# kebijakan, bukan dari program yang kebetulan tak sama.
prog() { echo "[\"$R/daemons/hitung/hitung\"]"; }

unit_json "$R" cepat "{
  \"program\": $(prog), \"type\": \"oneshot\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/cepat\"},
  \"schedule\": {\"every\": \"2s\", \"timeout\": \"30s\"}
}"

# KONTROL 1: kembaran yang enabled:false. Kalau ia ikut menyala, yang terukur di
# atas bukan penjadwalan melainkan sesuatu yang menjalankan semua unit.
unit_json "$R" padam "{
  \"program\": $(prog), \"type\": \"oneshot\", \"enabled\": false,
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/padam\"},
  \"schedule\": {\"every\": \"2s\"}
}"

# overlap: tiap run berumur 6 detik, jadwalnya tiap 2 detik.
unit_json "$R" lewat "{
  \"program\": $(prog), \"type\": \"oneshot\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/lewat\", \"DRUNNER_UJI_LAMBAT\": \"6\"},
  \"schedule\": {\"every\": \"2s\", \"overlap\": \"skip\", \"timeout\": \"60s\"}
}"
unit_json "$R" antre "{
  \"program\": $(prog), \"type\": \"oneshot\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/antre\", \"DRUNNER_UJI_LAMBAT\": \"6\"},
  \"schedule\": {\"every\": \"2s\", \"overlap\": \"queue\", \"timeout\": \"60s\"}
}"
unit_json "$R" barengan "{
  \"program\": $(prog), \"type\": \"oneshot\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/barengan\", \"DRUNNER_UJI_LAMBAT\": \"6\"},
  \"schedule\": {\"every\": \"2s\", \"overlap\": \"parallel\", \"timeout\": \"60s\"}
}"

# tenggat: unit beranak, tenggatnya pendek. Anaknya memegang penanda yang bisa
# dicari pgrep.
unit_json "$R" tercekik "{
  \"program\": [\"$R/daemons/beranak/beranak\"], \"type\": \"oneshot\",
  \"schedule\": {\"every\": \"3600s\", \"timeout\": \"3s\"}
}"

# KONTROL 3: kembaran bertenggat panjang. Ia TIDAK boleh mati.
unit_json "$R" lapang "{
  \"program\": [\"$R/daemons/beranak/beranak\"], \"type\": \"oneshot\",
  \"schedule\": {\"every\": \"3600s\", \"timeout\": \"600s\"}
}"

# KONTROL 2: unit service dengan program yang sama persis. Ia HARUS menyala
# berulang-ulang oleh kebijakan restart, bukan oleh jadwal.
unit_json "$R" abadi "{
  \"program\": $(prog), \"type\": \"service\", \"restart\": \"always\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/abadi\"},
  \"backoff\": {\"min\": \"1s\", \"max\": \"1s\"},
  \"crashloop\": {\"restarts\": 500, \"window\": \"60s\"}
}"

unit_json "$R" sekali "{
  \"program\": $(prog), \"type\": \"oneshot\",
  \"env\": {\"DRUNNER_UJI_HITUNG\": \"$H/sekali\", \"DRUNNER_UJI_KODE\": \"3\"},
  \"schedule\": {\"every\": \"3600s\"}
}"

nyalakan_runner "$R" "$RT" || exit 1

# Berkas yang belum ada = nol run, bukan galat. Membiarkan wc menulis ke stderr
# membuat keluaran skrip terbaca seperti kegagalan padahal nol memang jawabannya.
hitung_baris_atau_nol() {
  [ -f "$H/$1" ] || { echo 0; return; }
  wc -l < "$H/$1" | tr -d ' '
}

echo "== unit oneshot menyala menurut jadwalnya, tanpa satu perintah pun"
sleep 9
N_CEPAT=$(hitung_baris_atau_nol cepat)
lebih_dari "unit every:2s menyala berulang dalam 9 detik" "$N_CEPAT" 2

echo "== KONTROL 1: enabled:false tak pernah menyala"
cek "unit padam tak menghasilkan satu run pun" "$(hitung_baris_atau_nol padam)" "0"
cek "status unit padam" "$(status_unit padam)" "dimatikan"

echo "== status melaporkannya sebagai terjadwal, bukan mati"
cek "status unit terjadwal" "$(status_unit cepat)" "terjadwal"
BERIKUT=$(api GET /units/cepat | python3 -c 'import json,sys; print(json.load(sys.stdin).get("berikutnya_unix",0))')
lebih_dari "nyala berikutnya dilaporkan" "$BERIKUT" 0

echo "== KONTROL 2: oneshot yang selesai TIDAK direstart; service kembarannya direstart"
# Keduanya menjalankan program yang sama dan sama-sama keluar seketika. Yang
# membedakan cuma tipenya, jadi selisih jumlah run di bawah tak bisa berasal
# dari apa pun selain kebijakan yang diuji.
N_ABADI=$(hitung_baris_atau_nol abadi)
lebih_dari "unit service restart:always menyala berulang" "$N_ABADI" 2
N_SEKALI=$(hitung_baris_atau_nol sekali)
cek "unit oneshot berjadwal 1 jam menyala tepat sekali? (belum, jadwalnya belum tiba)" "$N_SEKALI" "0"

echo "== run manual menjalankan sekarang, dan TIDAK menggeser jadwal"
SEBELUM=$(api GET /units/sekali | python3 -c 'import json,sys; print(json.load(sys.stdin)["berikutnya_unix"])')
api POST /units/sekali/run >/dev/null
for _ in $(seq 1 40); do
  [ "$(hitung_baris_atau_nol sekali)" -ge 1 ] && break
  sleep 0.25
done
cek "run manual menjalankan unitnya" "$(hitung_baris_atau_nol sekali)" "1"
SESUDAH=$(api GET /units/sekali | python3 -c 'import json,sys; print(json.load(sys.stdin)["berikutnya_unix"])')
cek "jadwal berikutnya tidak bergeser oleh run manual" "$SESUDAH" "$SEBELUM"

echo "== exit code run tercatat di riwayat"
KODE=$(api GET /units/sekali/riwayat | python3 -c '
import json,sys
r=[x for x in json.load(sys.stdin)["riwayat"] if x.get("selesai_unix")]
print(r[0].get("kode") if r else "kosong")')
cek "exit code 3 tercatat" "$KODE" "3"
KODE0=$(api GET /units/cepat/riwayat | python3 -c '
import json,sys
r=[x for x in json.load(sys.stdin)["riwayat"] if x.get("selesai_unix")]
print(r[0].get("kode") if r else "kosong")')
cek "KONTROL: exit code 0 juga tercatat, bukan cuma yang gagal" "$KODE0" "0"

echo "== tenggat membunuh run buntu BESERTA anaknya"
# Dibuktikan dulu bahwa fixture-nya memang berbahaya: induk beranak keluar rapi
# saat TERM tanpa membunuh anaknya (lihat stop-group-proof.sh). Kalau anaknya
# memang tak pernah selamat, yang hijau di bawah bukan penjaganya.
api POST /units/tercekik/run >/dev/null
sleep 1
ANAK_AWAL=$(pgrep -f "DRUNNER_ANAK_PENANDA" | wc -l | tr -d ' ')
lebih_dari "anak benar-benar lahir (prasyarat uji)" "$ANAK_AWAL" 0
sleep 6
ANAK_AKHIR=$(pgrep -f "DRUNNER_ANAK_PENANDA" | wc -l | tr -d ' ')
cek "anak ikut mati saat tenggat terlampaui" "$ANAK_AKHIR" "0"
SEBAB=$(api GET /units/tercekik | python3 -c 'import json,sys; print(json.load(sys.stdin).get("run_terakhir",{}).get("sebab",""))')
memuat "sebabnya disebut, bukan cuma matinya" "$SEBAB" "tenggat"

echo "== KONTROL 3: tenggat panjang TIDAK membunuh apa pun"
api POST /units/lapang/run >/dev/null
sleep 1
ANAK_LAPANG=$(pgrep -f "DRUNNER_ANAK_PENANDA" | wc -l | tr -d ' ')
lebih_dari "anak unit bertenggat panjang lahir" "$ANAK_LAPANG" 0
sleep 6
cek "anak unit bertenggat panjang masih hidup" \
    "$(pgrep -f "DRUNNER_ANAK_PENANDA" | wc -l | tr -d ' ' | awk '{print ($1>0)?"hidup":"mati"}')" "hidup"
pkill -f "DRUNNER_ANAK_PENANDA" 2>/dev/null
api POST /units/lapang/stop >/dev/null

echo "== overlap: skip melewatkan tick, parallel tidak"
# Keduanya berjadwal tiap 2 detik dengan run yang berumur 6 detik. skip
# menghasilkan sekitar satu run per 6 detik; parallel sekitar satu per 2 detik.
sleep 14
N_LEWAT=$(hitung_baris_atau_nol lewat)
N_BARENG=$(hitung_baris_atau_nol barengan)
echo "   (skip=$N_LEWAT, parallel=$N_BARENG)"
lebih_dari "overlap=parallel jauh lebih banyak daripada skip" "$N_BARENG" "$((N_LEWAT * 2))"
kurang_dari "overlap=skip benar-benar melewatkan tick" "$N_LEWAT" "$((N_BARENG))"
memuat "pelewatan DILAPORKAN, tidak didiamkan" \
    "$(cat "$R/storage/logs/drunner/lewat.log" 2>/dev/null)" "dilewati"

# overlap=queue menahan SATU, sisanya dibuang. Antrean tak berbatas akan
# menumpuk selamanya pada unit yang tiap run-nya lebih lama dari jadwalnya, dan
# tumpukan itu tak pernah bisa habis. Yang dibuang harus terbaca di log —
# batas yang tak dilaporkan tak bisa dibedakan dari batas yang tak ada.
LOG_ANTRE=$(cat "$R/storage/logs/drunner/antre.log" 2>/dev/null)
memuat "overlap=queue mencatat yang mengantre" "$LOG_ANTRE" "mengantre"
memuat "overlap=queue mencatat yang DIBUANG karena antrean penuh" "$LOG_ANTRE" "dibuang"
kurang_dari "overlap=queue tidak menumpuk seperti parallel" \
    "$(hitung_baris_atau_nol antre)" "$N_BARENG"

echo "== stop mencabut penjadwalannya; start memasangnya lagi"
api POST /units/cepat/stop >/dev/null
cek "status sesudah stop" "$(status_unit cepat)" "dimatikan"
SEBELUM_STOP=$(hitung_baris_atau_nol cepat)
sleep 7
cek "unit yang dihentikan tidak menyala lagi" "$(hitung_baris_atau_nol cepat)" "$SEBELUM_STOP"

api POST /units/cepat/start >/dev/null
tunggu_status cepat terjadwal 5 >/dev/null
sleep 7
lebih_dari "start menjadwalkannya lagi" "$(hitung_baris_atau_nol cepat)" "$SEBELUM_STOP"

echo "== unit yang lenyap dari manifest berhenti dijadwalkan"
rm -f "$R/daemons/drunner/units.d/cepat.json"
sleep 8
SETELAH_HAPUS=$(hitung_baris_atau_nol cepat)
sleep 7
cek "dropin yang dihapus berhenti menyala" "$(hitung_baris_atau_nol cepat)" "$SETELAH_HAPUS"

ringkas_hasil
