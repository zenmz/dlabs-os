#!/usr/bin/env bash
# Pembuktian: unit yang ditemukan DIJALANKAN sendiri — tanpa satu pun langkah
# manual — kecuali ada pihak lain yang masih berwenang menjalankannya.
#
# Inilah kontrak yang dijanjikan paket ini: satu paket membawa setup-nya sendiri
# di manifest, dan runner yang membacanya menjalankannya. Menuntut
# `ambil-alih` sesudah tiap install berarti daemon yang tak menyala tanpa ada
# yang tahu kenapa — dan itu kelas kegagalan yang paling mahal di sini, karena
# tak ada satu pun galat yang muncul darinya.
#
# Yang membuat pembuktian ini tidak sepele: kaidah bawaan "jalan" HARUS tetap
# kalah oleh dua hal, dan keduanya tak boleh disamakan satu sama lain —
#
#   1. plist launchd yang masih ada  → launchd akan menjalankannya sendiri saat
#      login berikutnya; dua proses berebut satu port tak berteriak sama sekali
#   2. unit yang sengaja DILEPAS operator → kehendaknya harus bertahan; kalau
#      "belum diputuskan" dan "sudah diputuskan tidak" disimpan sebagai nilai
#      yang sama, `kembalikan` cuma bertahan sampai reload berikutnya
#
# Dir plist yang dipakai di sini PALSU (--launch-agents-dir). Menguji kaidah ini
# terhadap ~/Library/LaunchAgents yang sebenarnya berarti mengarang berkas di
# sebelah plist daemon yang benar-benar hidup di mesin ini.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-otomatis}"
R="$DIR/root"; RT="$DIR/rt"; LA="$DIR/launchagents"

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"
siapkan_rt "$RT"
rm -rf "$LA"; mkdir -p "$LA"

blok_tidur() {
  cat <<JSON
{
  "program":["{SOURCE}/$1"],
  "restart":"always",
  "backoff":{"min":"200ms","max":"400ms","factor":1}
}
JSON
}

# Tiga unit yang sama persis. Satu-satunya beda di antara mereka adalah keadaan
# di LUAR manifest — dan itu yang membuat skrip ini bisa memisahkan sebabnya.
for u in otomatis berplist dilepas; do
  mkdir -p "$R/daemons/$u"
  cp "$R/daemons/tidur/tidur" "$R/daemons/$u/$u"
  chmod +x "$R/daemons/$u/$u"
  unit_json "$R" "$u" "$(blok_tidur "$u")"
done

# KONTROL 1: plist launchd untuk slug ini masih ada.
cat > "$LA/com.dlabs.server-test.daemon.berplist.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>Label</key>
<string>com.dlabs.server-test.daemon.berplist</string></dict></plist>
PLIST

nyalakan_runner "$R" "$RT" --launch-agents-dir "$LA" || exit 1

echo "== unit yang ditemukan jalan sendiri, tanpa ambil-alih"
tunggu_status otomatis jalan 15 || { echo "   GAGAL otomatis tak pernah jalan"; GAGAL=$((GAGAL+1)); }
cek "otomatis dijalankan tanpa satu perintah pun" "$(status_unit otomatis)" "jalan"
lebih_dari "otomatis punya pid" "$(pid_unit otomatis)" 0

echo
echo "== KONTROL 1: yang masih dipegang launchd TIDAK ikut dijalankan"
cek "berplist ditahan" "$(status_unit berplist)" "diamati"
cek "berplist tak punya pid" "$(pid_unit berplist)" "0"
SEBAB=$(api GET "/units/berplist" | python3 -c "import json,sys;print(json.load(sys.stdin).get('sebab',''))")
# Sebabnya harus menyebut launchd. "diamati" tanpa alasan mengirim orang
# memeriksa manifest atas masalah yang letaknya di ~/Library/LaunchAgents.
memuat "sebabnya menyebut launchd" "$SEBAB" "launchd"
memuat "sebabnya menyebut jalan keluarnya" "$SEBAB" "ambil-alih berplist"

echo
echo "== menghentikan unit BUKAN melepasnya dari runner"
# Dua baris unit_state yang terlihat sama (dikelola = 0) harus berperilaku
# berbeda, dan itu satu-satunya alasan kolom kelola_diputuskan ada. `stop`
# menulis baris untuk menyimpan penanda dimatikan, dan baris itu tak boleh
# terbaca sebagai pernyataan bahwa runner tak lagi berwenang — kalau terbaca
# begitu, `start` sesudah `stop` menjawab ok lalu tak menjalankan apa pun, dan
# sebab yang ditampilkan menyuruh operator mengurus launchd yang tak ada
# hubungannya dengan apa yang barusan ia lakukan.
api POST "/units/otomatis/stop" > /dev/null 2>&1
sleep 1
cek "otomatis berhenti sesudah stop" "$(status_unit otomatis)" "dimatikan"
api POST "/units/otomatis/start" > /dev/null 2>&1
tunggu_status otomatis jalan 15 || { echo "   GAGAL otomatis tak bisa dihidupkan lagi sesudah stop"; GAGAL=$((GAGAL+1)); }
cek "start sesudah stop menghidupkannya lagi" "$(status_unit otomatis)" "jalan"
cek "dan tanpa sebab yang menahannya" \
  "$(api GET "/units/otomatis" | python3 -c "import json,sys;print(json.load(sys.stdin).get('sebab',''))")" ""

echo
echo "== KONTROL 2: yang sengaja DILEPAS tetap dilepas, walau tak punya plist"
tunggu_status dilepas jalan 15 || { echo "   GAGAL dilepas tak pernah jalan lebih dulu"; GAGAL=$((GAGAL+1)); }
"$BIN" kembalikan --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" dilepas > /dev/null 2>&1
sleep 1
# "dimatikan", bukan "diamati": `kembalikan` menghentikannya lebih dulu, dan
# penghentian manual memang ditandai begitu.
cek "dilepas berhenti sesudah kembalikan" "$(status_unit dilepas)" "dimatikan"
cek "pid dilepas kosong" "$(pid_unit dilepas)" "0"

# PINTU MANA YANG SEBENARNYA MENAHANNYA? Ada dua, dan menyamakannya adalah
# kekeliruan yang dicatat CLAUDE.md §2b: `stop` menulis penanda "dimatikan"
# yang persisten, DAN catatan "dilepas" ditulis terpisah. Kalau yang diperiksa
# cuma "masih berhenti sesudah reload", yang terbukti adalah penanda dimatikan
# — catatan lepasnya bisa saja tak pernah dibaca siapa pun.
#
# `start` mencabut PINTU PERTAMA (SetDimatikan false) lalu mencoba
# menjalankannya. Yang tersisa untuk menahannya cuma catatan lepas. Ini bukan
# skenario karangan: `kembalikan` diikuti `daemon:sync` yang menulis ulang
# plist, dan di antara keduanya ada jendela ketika unit ini tak punya plist
# sama sekali — persis keadaan yang membuat kaidah otomatis menyalakannya.
api POST "/units/dilepas/start" > /dev/null 2>&1
sleep 2
cek "start TIDAK menghidupkan unit yang dilepas" "$(status_unit dilepas)" "diamati"
cek "pid dilepas tetap kosong" "$(pid_unit dilepas)" "0"
SEBAB_L=$(api GET "/units/dilepas" | python3 -c "import json,sys;print(json.load(sys.stdin).get('sebab',''))")
memuat "sebabnya menyebut ia dilepas" "$SEBAB_L" "dilepas dari runner"

# Dan kehendak itu harus selamat dari reload. Kalau "belum diputuskan" dan
# "diputuskan tidak" disimpan sebagai nilai yang sama, kaidah otomatis
# menyalakannya lagi di sini tanpa ada yang memintanya.
api POST "/reload" > /dev/null 2>&1
sleep 2
cek "dilepas TETAP dilepas sesudah reload" "$(status_unit dilepas)" "diamati"
cek "otomatis tak terganggu reload" "$(status_unit otomatis)" "jalan"

ringkas_hasil
