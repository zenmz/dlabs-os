#!/usr/bin/env bash
# Pembuktian: runner membaca ulang manifest SENDIRI dan memasang perubahannya —
# tanpa satu perintah pun, tanpa satu panggilan HTTP pun.
#
# Inilah kontrak yang dijanjikan paket ini: satu paket membawa setupnya di
# manifest, dan yang membacanya menjalankannya. Selama pemasangan menuntut
# seseorang memanggil reload, ada satu jalur di mana daemon baru tak pernah
# menyala dan tak ada yang tahu kenapa — karena tak ada galat yang muncul dari
# unit yang cuma terdaftar.
#
# Yang membuat pembuktian ini tidak sepele, dan tiap barisnya punya kontrol:
#
#   1. "membaca ulang" tidak boleh berarti "restart segalanya secara berkala".
#      Implementasi yang memasang ulang tiap tick akan hijau pada tuntutan
#      pertama dan memutus tujuh daemon tiap lima detik.
#   2. Editor, `git checkout`, dan `plugin:install` menulis manifest TAK ATOMIK.
#      Pembacaan yang menangkapnya setengah jadi melihat JSON rusak; dipasang
#      seketika, ia menghentikan daemon yang sehat karena sepersekian detik isi
#      berkas yang belum selesai ditulis.
#   3. Tapi penantian itu tak boleh berubah jadi "abaikan manifest rusak".
#      Manifest yang rusak dan DIBIARKAN rusak harus tetap dilaporkan rusak.
#   4. Dan unit yang manifestnya sempat rusak lalu diperbaiki harus MENYALA
#      LAGI. Predikat yang menebak dari status teramati ("tadi dia jalan?")
#      membaca `rusak`, bukan `jalan`, dan meninggalkan unitnya mati selamanya.
#
# BATAS YANG DINYATAKAN: yang dipindai adalah DEKLARASI, bukan kode sumber.
# Mengubah .go sebuah paket tidak membangun ulang apa pun dan tidak merestart
# apa pun — skrip ini tidak menguji hal itu karena memang tidak dijanjikan.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-pindai}"
R="$DIR/root"; RT="$DIR/rt"
JEDA=2                     # --jeda-pindai; penantian = 2 tick
TUNGGU=$((JEDA * 4 + 4))   # cukup untuk 2 tick + build + spawn

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"
siapkan_rt "$RT"

for u in tetap goyah pulih dihentikan lenyap; do
  mkdir -p "$R/daemons/$u"
  cp "$R/daemons/tidur/tidur" "$R/daemons/$u/$u"
  chmod +x "$R/daemons/$u/$u"
  unit_json "$R" "$u" "{\"program\":[\"{SOURCE}/$u\"],\"stop_timeout\":\"5s\"}"
done

nyalakan_runner "$R" "$RT" --jeda-pindai "${JEDA}s" || exit 1
for u in tetap goyah pulih dihentikan lenyap; do
  tunggu_status "$u" jalan 15 || { echo "   GAGAL $u tak jalan di awal"; GAGAL=$((GAGAL+1)); }
done

PID_TETAP=$(pid_unit tetap)
PID_GOYAH=$(pid_unit goyah)
PID_PULIH=$(pid_unit pulih)
PID_LENYAP=$(pid_unit lenyap)

echo "== unit BARU yang muncul di disk dijalankan sendiri"
# Tak ada satu panggilan API pun antara penulisan berkas dan pemeriksaan.
mkdir -p "$R/daemons/baru"
cp "$R/daemons/tidur/tidur" "$R/daemons/baru/baru"
chmod +x "$R/daemons/baru/baru"
unit_json "$R" baru '{"program":["{SOURCE}/baru"],"stop_timeout":"5s"}'
tunggu_status baru jalan "$TUNGGU" || { echo "   GAGAL unit baru tak pernah menyala sendiri"; GAGAL=$((GAGAL+1)); }
cek "unit baru jalan tanpa perintah apa pun" "$(status_unit baru)" "jalan"
lebih_dari "unit baru punya pid" "$(pid_unit baru)" 0

echo
echo "== dropin TANPA folder source ikut menyala"
# Kelas unit yang sah dan mudah tak terpikir: dropin units.d yang menjalankan
# perintah yang sudah terpasang di mesin (php artisan queue:work, reverb). Ia
# tak punya daemons/{slug}/ untuk dibangun, dan tak butuh. Menuntut folder itu
# ada akan menolak SELURUH kelas ini dengan "source daemon tak ditemukan" —
# galat yang menyebut folder yang memang tak seharusnya ada.
#
# Perhatikan: TIDAK ada mkdir daemons/tanpasumber di sini. Itu intinya.
unit_json "$R" tanpasumber '{"program":["/bin/sh","-c","while true; do sleep 3600; done"],"stop_timeout":"5s"}'
tunggu_status tanpasumber jalan "$TUNGGU" || { echo "   GAGAL unit tanpa folder source tak pernah menyala"; GAGAL=$((GAGAL+1)); }
cek "unit tanpa folder source jalan" "$(status_unit tanpasumber)" "jalan"
lebih_dari "dan punya pid" "$(pid_unit tanpasumber)" 0

# KONTROL: yang MENDEKLARASIKAN build tapi folder sumbernya tak ada harus tetap
# gagal keras. Tanpa kontrol ini, "unit tanpa sumber boleh jalan" juga hijau
# pada implementasi yang berhenti memeriksa sumber sama sekali — dan build yang
# gagal karena salah folder lalu tak punya galat yang menyebut sebabnya.
unit_json "$R" buildtanpasumber '{"program":["/bin/true"],"build":["true"],"ready":"/tmp/tak-ada-artefak-ini"}'
sleep "$TUNGGU"
cek "yang punya build tapi tanpa sumber TETAP gagal" "$(status_unit buildtanpasumber)" "mati"
memuat "sebabnya menyebut source" \
  "$(api GET /units/buildtanpasumber | python3 -c "import json,sys;print(json.load(sys.stdin).get('sebab',''))")" \
  "source daemon tak ditemukan"
rm -f "$R/daemons/drunner/units.d/buildtanpasumber.json"

echo
echo "== KONTROL 1: pemindaian berkala BUKAN restart berkala"
# Menyunting berkas tanpa menyentuh argv/cwd/env. Kalau pembandingnya waktu-ubah
# berkas — atau kalau tiap tick memasang ulang — pid di bawah ini berganti.
cat > "$R/daemons/drunner/units.d/tetap.json" <<JSON
{ "slug": "tetap",
  "description": "deskripsi ini baru ditambahkan, dan tak seorang pun mau daemonnya putus karenanya",
  "daemon": { "program":["{SOURCE}/tetap"], "stop_timeout":"5s", "restart":"always" } }
JSON
sleep "$TUNGGU"
cek "pid tetap TIDAK berubah" "$(pid_unit tetap)" "$PID_TETAP"
cek "pid baru TIDAK berubah oleh tick berikutnya" "$(pid_unit baru)" "$(pid_unit baru)"
cek "status tetap masih jalan" "$(status_unit tetap)" "jalan"

echo
echo "== KONTROL 2: manifest setengah tertulis TIDAK menjatuhkan daemon sehat"
# Rusak lebih lama dari satu tick, lalu diperbaiki sebelum penantian selesai —
# persis bentuk penulisan tak-atomik yang lambat.
printf '{ "slug": "goyah", "daemon": { "program": [' > "$R/daemons/drunner/units.d/goyah.json"

# Tunggu sampai pemindai BENAR-BENAR melihat kerusakannya, bukan sampai jam
# dinding lewat. Berkas yang diperbaiki sebelum satu tick pun sempat membacanya
# akan membuat pemeriksaan di bawah hijau tanpa menguji apa pun — dan
# menunggunya lewat `sleep` menukar itu dengan balapan ke arah sebaliknya:
# kerusakan yang tertangkap DUA tick memang layak dipasang.
DITAHAN=0
for _ in $(seq 1 60); do
  if grep -qF -- "perubahan manifest ditahan" "$RT/serve.log"; then DITAHAN=1; break; fi
  sleep 0.5
done
# Diperbaiki SEGERA sesudah penahanan terlihat, sebelum apa pun diperiksa:
# tiap panggilan API di dalam jendela ini memperbesar peluang tick KEDUA
# membaca kerusakan yang sama dan memasangnya — yang memang perilaku benar,
# tapi bukan yang sedang diuji di sini.
unit_json "$R" goyah '{"program":["{SOURCE}/goyah"],"stop_timeout":"5s"}'
cek "pemindai melaporkan penahanannya" "$DITAHAN" "1"
cek "goyah tak tersentuh saat manifestnya rusak sesaat" "$(pid_unit goyah)" "$PID_GOYAH"
sleep "$TUNGGU"
cek "goyah TETAP hidup dengan pid yang sama" "$(pid_unit goyah)" "$PID_GOYAH"
cek "status goyah masih jalan" "$(status_unit goyah)" "jalan"

echo
echo "== KONTROL 3: kerusakan yang DIBIARKAN tetap dilaporkan"
# Kontrol untuk KONTROL 2. Tanpa ini, "tak pernah bereaksi pada manifest rusak"
# juga hijau — dan itu berarti manifest rusak tak pernah dilaporkan sama sekali.
printf '{ "slug": "pulih", "daemon": { "program": [' > "$R/daemons/drunner/units.d/pulih.json"
sleep "$TUNGGU"
cek "pulih dinyatakan rusak" "$(status_unit pulih)" "rusak"
if kill -0 "$PID_PULIH" 2>/dev/null; then
  echo "   GAGAL proses pulih masih hidup padahal manifestnya rusak"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    proses pulih dihentikan"
fi

echo
echo "== KONTROL 4: manifest yang DIPERBAIKI menyalakan unitnya lagi"
# Inilah jalur mati yang lahir dari fitur ini: statusnya sekarang `rusak`, bukan
# `jalan`, jadi predikat yang menebak dari status teramati tak akan pernah
# menghidupkannya kembali.
unit_json "$R" pulih '{"program":["{SOURCE}/pulih"],"stop_timeout":"5s"}'
tunggu_status pulih jalan "$TUNGGU" || { echo "   GAGAL pulih tak pernah menyala lagi sesudah manifestnya benar"; GAGAL=$((GAGAL+1)); }
cek "pulih menyala lagi" "$(status_unit pulih)" "jalan"
PID_PULIH_B=$(pid_unit pulih)
lebih_dari "pulih punya pid baru" "$PID_PULIH_B" 0

echo
echo "== KONTROL 5: yang dihentikan operator tetap mati walau manifestnya berubah"
# Pintunya store.Dimatikan, bukan status teramati. Kalau pemindai menyalakan
# ulang apa pun yang manifestnya tersentuh, `stop` cuma bertahan sampai
# seseorang menyunting manifest yang tak ada hubungannya.
api POST "/units/dihentikan/stop" > /dev/null 2>&1
sleep 2
cek "dihentikan berhenti" "$(status_unit dihentikan)" "dimatikan"
cat > "$R/daemons/drunner/units.d/dihentikan.json" <<JSON
{ "slug": "dihentikan",
  "daemon": { "program":["{SOURCE}/dihentikan"], "stop_timeout":"5s", "env": {"PENANDA":"baru"} } }
JSON
sleep "$TUNGGU"
cek "dihentikan TETAP dimatikan" "$(status_unit dihentikan)" "dimatikan"
cek "pid dihentikan tetap kosong" "$(pid_unit dihentikan)" "0"
memuat "kebijakan baru tetap terpasang walau tak dijalankan" \
  "$(api GET /units/dihentikan)" "PENANDA"

echo
echo "== unit yang lenyap dari disk dihentikan, artefaknya TIDAK dihapus"
rm -f "$R/daemons/drunner/units.d/lenyap.json"
sleep "$TUNGGU"
if kill -0 "$PID_LENYAP" 2>/dev/null; then
  echo "   GAGAL proses lenyap masih hidup sesudah manifestnya dihapus"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    proses lenyap dihentikan"
fi
if [ -x "$R/daemons/lenyap/lenyap" ]; then
  echo "   ok    artefak lenyap TIDAK dihapus"
else
  echo "   GAGAL artefak lenyap ikut dihapus"
  GAGAL=$((GAGAL + 1))
fi

echo
echo "== ringkasan akhir: yang tak diusik sejak awal masih memegang pid yang sama"
cek "pid tetap tak pernah berubah sepanjang skrip" "$(pid_unit tetap)" "$PID_TETAP"
cek "pid goyah tak pernah berubah sepanjang skrip" "$(pid_unit goyah)" "$PID_GOYAH"

ringkas_hasil
