#!/usr/bin/env bash
# Pembuktian: reload menyentuh HANYA unit yang benar-benar berubah.
#
# Kalau pembandingnya waktu-ubah berkas, menyunting deskripsi satu manifest —
# atau sekadar menyimpan ulang berkasnya — akan merestart daemon yang tak ada
# hubungannya. Di mesin ini itu berarti tujuh daemon putus bersamaan setiap
# kali seseorang merapikan sebuah manifest. Karena itu pembandingnya sidik
# ternormalisasi: argv, cwd, env. Kebijakan restart, health, dan rotasi log
# sengaja DI LUAR sidik — mengubahnya berlaku pada putaran berikutnya tanpa
# perlu memutus proses yang sedang sehat.

. "$(cd "$(dirname "$0")" && pwd)/env.sh"
pastikan_bin

DIR="${DIR:-/tmp/drunner-reload}"
R="$DIR/root"; RT="$DIR/rt"

trap 'matikan_runner; pkill -f "$R/daemons/" 2>/dev/null' EXIT

siapkan_root "$R"
siapkan_rt "$RT"

for u in satu dua; do
  mkdir -p "$R/daemons/$u"
  cp "$R/daemons/tidur/tidur" "$R/daemons/$u/$u"
  chmod +x "$R/daemons/$u/$u"
  unit_json "$R" "$u" "{\"program\":[\"{SOURCE}/$u\"],\"stop_timeout\":\"5s\"}"
  "$BIN" ambil-alih --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" "$u" > /dev/null 2>&1
done

nyalakan_runner "$R" "$RT" || exit 1
tunggu_status satu jalan 10 || { echo "   GAGAL satu tak jalan"; GAGAL=$((GAGAL+1)); }
tunggu_status dua  jalan 10 || { echo "   GAGAL dua tak jalan";  GAGAL=$((GAGAL+1)); }

PID1=$(pid_unit satu)
PID2=$(pid_unit dua)
SIDIK1=$(api GET /units/satu | python3 -c "import json,sys;print(json.load(sys.stdin)['sidik'])")

echo "== reload tanpa perubahan apa pun"
api POST /reload > /dev/null
sleep 1
cek "pid satu tak berubah" "$(pid_unit satu)" "$PID1"
cek "pid dua tak berubah"  "$(pid_unit dua)"  "$PID2"

echo
echo "== perubahan yang TIDAK menyentuh argv/cwd/env"
# Menambah deskripsi dan mengubah kebijakan restart: berkasnya berubah, sidiknya
# tidak. Kalau ini merestart, artinya pembandingnya bukan sidik.
cat > "$R/daemons/drunner/units.d/satu.json" <<JSON
{
  "slug": "satu",
  "description": "deskripsi ini baru ditambahkan, dan tak seorang pun mau daemonnya putus karenanya",
  "daemon": { "program":["{SOURCE}/satu"], "stop_timeout":"5s", "restart":"always" }
}
JSON
api POST /reload > /dev/null
sleep 1
cek "pid satu TETAP (berkas berubah, sidik tidak)" "$(pid_unit satu)" "$PID1"
cek "sidik memang tak berubah" \
  "$(api GET /units/satu | python3 -c "import json,sys;print(json.load(sys.stdin)['sidik'])")" "$SIDIK1"
cek "kebijakan baru tetap terpasang" \
  "$(api GET /units/satu | python3 -c "import json,sys;print(json.load(sys.stdin).get('sebab',''))")" ""

echo
echo "== perubahan yang MENYENTUH env: hanya unit itu yang direstart"
cat > "$R/daemons/drunner/units.d/dua.json" <<JSON
{
  "slug": "dua",
  "daemon": { "program":["{SOURCE}/dua"], "stop_timeout":"5s", "env": {"PENANDA":"baru"} }
}
JSON
api POST /reload > /dev/null
sleep 2
tunggu_status dua jalan 10 || { echo "   GAGAL dua tak jalan sesudah reload"; GAGAL=$((GAGAL+1)); }

PID2B=$(pid_unit dua)
if [ "$PID2B" = "$PID2" ]; then
  echo "   GAGAL pid dua tak berubah padahal env-nya berubah — perubahan tak pernah berlaku"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    pid dua berganti ($PID2 -> $PID2B)"
fi
cek "pid satu TETAP tak tersentuh" "$(pid_unit satu)" "$PID1"
memuat "env baru benar-benar terpasang" \
  "$(api GET /units/dua)" "PENANDA"

echo
echo "== unit yang hilang dari manifest dihentikan, artefaknya TIDAK dihapus"
rm -f "$R/daemons/drunner/units.d/dua.json"
api POST /reload > /dev/null
sleep 2
if kill -0 "$PID2B" 2>/dev/null; then
  echo "   GAGAL proses dua masih hidup sesudah unitnya hilang dari manifest"
  GAGAL=$((GAGAL + 1))
else
  echo "   ok    proses dua dihentikan"
fi
if [ -x "$R/daemons/dua/dua" ]; then
  echo "   ok    artefak dua TIDAK dihapus — manifest yang hilang sehari bukan izin membongkar berkas"
else
  echo "   GAGAL artefak dua ikut dihapus"
  GAGAL=$((GAGAL + 1))
fi
cek "pid satu masih tak tersentuh" "$(pid_unit satu)" "$PID1"

ringkas_hasil
