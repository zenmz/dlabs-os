#!/usr/bin/env bash
# Pembuktian: unit yang HIDUP tapi berhenti menjawab tetap dipulihkan.
#
# Inilah kelas kegagalan yang tak bisa dilihat launchd sama sekali. Prosesnya
# ada, jadi dari luar ia sehat: `launchctl list` menampilkannya, KeepAlive
# tidak terpicu, dan tak ada satu pun angka yang berubah. Enam manifest di repo
# ini sudah menuliskan field `health` sejak lama dan sampai sekarang tak ada
# satu baris pun yang membacanya — jadi janji itu belum pernah ditepati.
#
# BATAS YANG DINYATAKAN: yang dibuktikan adalah endpoint-nya berhenti menjawab
# lalu unitnya dijalankan ulang. Health check tak bisa membuktikan unit
# mengerjakan pekerjaannya dengan benar; ia cuma tahu pintunya masih dibuka.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-sehat}"
R="$DIR/root"; RT="$DIR/rt"

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"
siapkan_rt "$RT"

# buntu menjawab 4 detik lalu menutup listener-nya TANPA mati.
unit_json "$R" buntu "$(cat <<JSON
{
  "program":["{SOURCE}/buntu"],
  "env":{"BUNTU_PORT":"$PORT_BUNTU","BUNTU_SEHAT_DETIK":"4"},
  "restart":"always",
  "backoff":{"min":"200ms","max":"400ms","factor":1},
  "crashloop":{"restarts":500,"window":"60s"},
  "health":{"type":"tcp","addr":"127.0.0.1:$PORT_BUNTU",
            "interval":"2s","timeout":"1s","grace":"2s","on_fail":"restart"}
}
JSON
)"

# klon_buntu <slug> — unit fixture buntu dengan nama lain.
klon_buntu() {
  mkdir -p "$R/daemons/$1"
  cp "$R/daemons/buntu/buntu" "$R/daemons/$1/$1"
  cp "$R/daemons/buntu/buntu.py" "$R/daemons/$1/buntu.py"
  chmod +x "$R/daemons/$1/$1"
}

# KONTROL: unit yang sama persis, hanya tenggangnya sepanjang seluruh uji.
# Tanpa ia, "unit buntu direstart" juga akan hijau pada implementasi yang
# merestart apa saja setiap interval — dan tenggang yang tak berlaku berarti
# tiap daemon yang butuh waktu bangun akan dibunuh sebelum sempat siap.
klon_buntu buntu-tenggang
unit_json "$R" buntu-tenggang "$(cat <<JSON
{
  "program":["{SOURCE}/buntu-tenggang"],
  "env":{"BUNTU_PORT":"$((PORT_BUNTU + 1))","BUNTU_SEHAT_DETIK":"4"},
  "restart":"always",
  "health":{"type":"tcp","addr":"127.0.0.1:$((PORT_BUNTU + 1))",
            "interval":"2s","timeout":"1s","grace":"120s","on_fail":"restart"}
}
JSON
)"

# Buntu SEMENTARA: berhenti menjawab 3 detik lalu melayani lagi. Dengan ambang
# bawaan 3 dan interval 2 detik, rentetannya tak pernah sampai — unit ini TIDAK
# boleh disentuh. Inilah bentuk yang diambil mesin yang baru bangun tidur.
klon_buntu buntu-pulih
unit_json "$R" buntu-pulih "$(cat <<JSON
{
  "program":["{SOURCE}/buntu-pulih"],
  "env":{"BUNTU_PORT":"$((PORT_BUNTU + 2))","BUNTU_SEHAT_DETIK":"4","BUNTU_PULIH_DETIK":"3"},
  "restart":"always",
  "backoff":{"min":"200ms","max":"400ms","factor":1},
  "crashloop":{"restarts":500,"window":"60s"},
  "health":{"type":"tcp","addr":"127.0.0.1:$((PORT_BUNTU + 2))",
            "interval":"2s","timeout":"1s","grace":"2s","on_fail":"restart"}
}
JSON
)"

# KONTROL PEMBANDING: identik persis dengan buntu-pulih, hanya ambangnya 1.
# Ia HARUS direstart. Tanpanya, "buntu-pulih tak direstart" juga hijau pada
# implementasi yang health check-nya diam-diam berhenti berjalan sama sekali —
# dengan pasangan ini, satu-satunya beda antara yang selamat dan yang dibunuh
# adalah angka ambangnya.
klon_buntu buntu-pulih-ambang1
unit_json "$R" buntu-pulih-ambang1 "$(cat <<JSON
{
  "program":["{SOURCE}/buntu-pulih-ambang1"],
  "env":{"BUNTU_PORT":"$((PORT_BUNTU + 3))","BUNTU_SEHAT_DETIK":"4","BUNTU_PULIH_DETIK":"3"},
  "restart":"always",
  "backoff":{"min":"200ms","max":"400ms","factor":1},
  "crashloop":{"restarts":500,"window":"60s"},
  "health":{"type":"tcp","addr":"127.0.0.1:$((PORT_BUNTU + 3))",
            "interval":"2s","timeout":"1s","grace":"2s","on_fail":"restart","failures":1}
}
JSON
)"

for u in buntu buntu-tenggang buntu-pulih buntu-pulih-ambang1; do
  "$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" "$u" > /dev/null 2>&1
done
nyalakan_runner "$R" "$RT" || exit 1

echo "== unit sehat dulu"
tunggu_status buntu jalan 15 || { echo "   GAGAL buntu tak pernah jalan"; GAGAL=$((GAGAL+1)); }
PID_AWAL=$(pid_unit buntu)
tunggu_status buntu-pulih jalan 15 || { echo "   GAGAL buntu-pulih tak pernah jalan"; GAGAL=$((GAGAL+1)); }
PID_PULIH_AWAL=$(pid_unit buntu-pulih)
lebih_dari "pid awal" "$PID_AWAL" 0
N_AWAL=$(restart_unit buntu)

echo
echo "== sesudah berhenti menjawab: dipulihkan meski PID-nya hidup"
# 4 detik jendela sehat + tenggang + 3 putaran pemeriksaan @2s, dan untuk unit
# yang pulih: 3 detik buntu lalu melayani lagi.
sleep 20
N_SESUDAH=$(restart_unit buntu)
lebih_dari "unit dijalankan ulang" "$N_SESUDAH" "$N_AWAL"

PID_SESUDAH=$(pid_unit buntu)
if [ "$PID_SESUDAH" = "$PID_AWAL" ]; then
  echo "   GAGAL pid tak berubah ($PID_AWAL) — unit buntu tak pernah benar-benar diganti"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    pid berganti ($PID_AWAL -> $PID_SESUDAH)"
fi

LOG=$(cat "$R/storage/logs/drunner/buntu-error.log" 2>/dev/null)
memuat "sebabnya disebut health, bukan 'proses mati'" "$LOG" "health"
memuat "ditegaskan prosesnya masih hidup saat dihentikan" "$LOG" "masih hidup"

echo
echo "== KONTROL: dalam tenggang, unit yang belum menjawab TIDAK dibunuh"
PID_T1=$(pid_unit buntu-tenggang)
sleep 3
ST=$(status_unit buntu-tenggang)
NT=$(restart_unit buntu-tenggang)
PID_T2=$(pid_unit buntu-tenggang)

# "bangun", bukan "jalan": selama tenggang belum lewat, kesehatannya memang
# BELUM terbukti, dan mengakuinya lebih jujur daripada melaporkan "jalan" atas
# sesuatu yang belum diperiksa siapa pun. Yang dituntut kontrol ini bukan
# labelnya, melainkan bahwa prosesnya tidak diganggu.
cek "buntu-tenggang belum dinyatakan sehat (masih dalam tenggang)" "$ST" "bangun"
cek "buntu-tenggang tak pernah dijalankan ulang" "$NT" "0"
cek "pid buntu-tenggang tak berubah" "$PID_T2" "$PID_T1"

echo
echo "== unit yang PULIH sebelum ambang tidak dibunuh"
cek "buntu-pulih tak pernah dijalankan ulang" "$(restart_unit buntu-pulih)" "0"
cek "buntu-pulih kembali dinyatakan sehat" "$(status_unit buntu-pulih)" "jalan"
cek "pid buntu-pulih tak berubah" "$(pid_unit buntu-pulih)" "$PID_PULIH_AWAL"

# Yang paling mudah lolos tanpa ini: nol probe kebetulan jatuh di jendela mati,
# lalu "tak direstart" jadi hijau yang tak membuktikan apa pun. Bukti bahwa
# kegagalan BENAR-BENAR terjadi diambil dari log — sesudah sehatKata kembali
# "ok", tak ada jejak lain yang tersisa untuk diperiksa.
LOG_P=$(cat "$R/storage/logs/drunner/buntu-pulih-error.log" 2>/dev/null)
memuat "kegagalan sub-ambang benar-benar terjadi" "$LOG_P" "1/3"
memuat "unit dibiarkan jalan, bukan dihentikan" "$LOG_P" "unit dibiarkan jalan"
memuat "pemulihannya disebut" "$LOG_P" "pulih sesudah"

echo
echo "== KONTROL: unit yang sama persis dengan ambang 1 TETAP dibunuh"
lebih_dari "buntu-pulih-ambang1 dijalankan ulang" "$(restart_unit buntu-pulih-ambang1)" "0"

ringkas_hasil
