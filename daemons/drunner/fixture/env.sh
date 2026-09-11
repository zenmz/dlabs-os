#!/usr/bin/env bash
# Perkakas bersama skrip pembuktian drunner.
#
# Seluruh pembuktian berjalan di AKAR PALSU di bawah $TMP — bukan di repo ini.
# Sebabnya bukan kerapian: repo ini punya tujuh daemon yang benar-benar hidup, dan
# sebuah skrip uji yang men-discover manifest asli lalu menjalankannya akan
# menyalakan salinan kedua metricsd yang berebut port 3030 dengan yang asli. Akar
# palsu membuat itu mustahil, bukan sekadar tidak terjadi.

set -uo pipefail

ROOT_ASLI="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
BIN="${BIN:-$ROOT_ASLI/storage/daemons/drunner/drunnerd}"
PORT="${PORT:-3094}"
PORT_BUNTU="${PORT_BUNTU:-3095}"

GAGAL=0

cek() {
  if [ "$2" = "$3" ]; then echo "   ok    $1 = $2"
  else echo "   GAGAL $1 = $2 (seharusnya $3)"; GAGAL=$((GAGAL + 1)); fi
}
lebih_dari() {
  if [ "${2:-0}" -gt "$3" ]; then echo "   ok    $1 = $2 (> $3)"
  else echo "   GAGAL $1 = ${2:-0} (seharusnya > $3)"; GAGAL=$((GAGAL + 1)); fi
}
kurang_dari() {
  if [ "${2:-0}" -lt "$3" ]; then echo "   ok    $1 = $2 (< $3)"
  else echo "   GAGAL $1 = ${2:-0} (seharusnya < $3)"; GAGAL=$((GAGAL + 1)); fi
}
memuat() {
  # -F dan -- keduanya perlu: pola seperti "->" akan dibaca grep sebagai opsi,
  # dan skrip yang gagal seperti itu MELAPOR MERAH atas kode yang benar.
  if printf '%s' "$2" | grep -qF -- "$3"; then echo "   ok    $1"
  else echo "   GAGAL $1 — tak memuat '$3': $(printf '%s' "$2" | head -c 300)"; GAGAL=$((GAGAL + 1)); fi
}

pastikan_bin() {
  if [ ! -x "$BIN" ]; then
    echo "GAGAL: binary tak ada di $BIN"
    echo "  cd $ROOT_ASLI/daemons/drunner && go build -o $BIN ."
    exit 1
  fi
}

# siapkan_root <dir> — membangun akar repo palsu berisi penanda yang dicari
# AkarRepo, lalu direktori unit fixture.
siapkan_root() {
  local R="$1"
  rm -rf "$R"
  mkdir -p "$R/daemons/drunner/units.d" "$R/storage/daemons" "$R/storage/logs/drunner"
  : > "$R/artisan"
  : > "$R/composer.json"

  local F="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  for u in tidur bandel beranak runtuh buntu cerewet hitung; do
    mkdir -p "$R/daemons/$u"
    cp "$F/unit/$u" "$R/daemons/$u/$u"
    chmod +x "$R/daemons/$u/$u"
  done
  cp "$F/unit/buntu.py" "$R/daemons/buntu/buntu.py"
}

# siapkan_rt <dir> — runtime dir yang BENAR-BENAR kosong.
#
# Wajib dipanggil tiap skrip. Penghitung crash-loop sengaja dibaca dari riwayat
# yang PERSISTEN — penghitung di memori mengulang dari nol tiap runner restart,
# sehingga unit yang rusak permanen tak pernah dinyatakan crashloop selama
# runner-nya juga ikut gelisah. Konsekuensinya untuk pengujian: runtime dir yang
# diwarisi putaran sebelumnya membuat ambang tercapai pada percobaan pertama,
# dan skripnya lalu mengukur sisa kemarin, bukan kode hari ini.
siapkan_rt() {
  rm -rf "$1"
  mkdir -p "$1"
}

# unit_json <root> <slug> <isi-json-blok-daemon>
unit_json() {
  local R="$1" slug="$2" blok="$3"
  cat > "$R/daemons/drunner/units.d/$slug.json" <<JSON
{ "slug": "$slug", "daemon": $blok }
JSON
}

# nyalakan_runner <root> <runtime> [flag tambahan...]
nyalakan_runner() {
  local R="$1" RT="$2"; shift 2
  "$BIN" serve --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" \
      --log-dir "$R/storage/logs/drunner" "$@" > "$RT/serve.log" 2>&1 &
  RUNNER_PID=$!
  for _ in $(seq 1 50); do
    if curl -fsS "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1; then return 0; fi
    sleep 0.2
  done
  echo "GAGAL: runner tak menyala. Log:"; cat "$RT/serve.log"
  return 1
}

matikan_runner() {
  [ -n "${RUNNER_PID:-}" ] || return 0
  kill -TERM "$RUNNER_PID" 2>/dev/null
  wait "$RUNNER_PID" 2>/dev/null
  RUNNER_PID=""
}

# api <method> <path>
api() {
  local tok; tok=$(cat "$RT/token" 2>/dev/null)
  curl -fsS -X "$1" -H "X-Drunner-Token: $tok" "http://127.0.0.1:$PORT$2"
}

# status_unit <slug>
#
# Diam saat unitnya belum ada: tunggu_status memanggilnya berulang-ulang atas
# unit yang memang baru akan muncul, dan galat curl yang tercetak di sana
# terbaca persis seperti kegagalan skripnya.
status_unit() {
  api GET "/units/$1" 2>/dev/null | python3 -c "import json,sys;print(json.load(sys.stdin)['status'])" 2>/dev/null
}

pid_unit() {
  api GET "/units/$1" | python3 -c "import json,sys;print(json.load(sys.stdin).get('pid') or 0)" 2>/dev/null
}

restart_unit() {
  api GET "/units/$1" | python3 -c "import json,sys;print(json.load(sys.stdin).get('restart') or 0)" 2>/dev/null
}

# tunggu_status <slug> <status> <detik>
tunggu_status() {
  local batas=$(( $3 * 5 ))
  for _ in $(seq 1 $batas); do
    [ "$(status_unit "$1")" = "$2" ] && return 0
    sleep 0.2
  done
  return 1
}

ringkas_hasil() {
  echo
  echo "==================================================================="
  if [ "$GAGAL" -eq 0 ]; then echo "HASIL: hijau"; exit 0; fi
  echo "HASIL: $GAGAL pemeriksaan GAGAL"
  exit 1
}
