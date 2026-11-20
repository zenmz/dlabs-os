#!/usr/bin/env bash
# Shared helpers for the drunner proof scripts.
#
# Every proof runs in a FAKE ROOT under $TMP, never in this repo: this repo has seven
# genuinely live daemons, and a test script that discovers the real manifests and runs
# them would start a second metricsd fighting the real one over port 3030. A fake root
# makes that impossible rather than merely unlikely.

set -uo pipefail

ROOT_ASLI="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
BIN="${BIN:-$ROOT_ASLI/storage/daemons/drunner/drunnerd}"
PORT="${PORT:-3094}"
PORT_BUNTU="${PORT_BUNTU:-3095}"

GAGAL=0

cek() {
  if [ "$2" = "$3" ]; then echo "   ok    $1 = $2"
  else echo "   FAIL  $1 = $2 (expected $3)"; GAGAL=$((GAGAL + 1)); fi
}
lebih_dari() {
  if [ "${2:-0}" -gt "$3" ]; then echo "   ok    $1 = $2 (> $3)"
  else echo "   FAIL  $1 = ${2:-0} (expected > $3)"; GAGAL=$((GAGAL + 1)); fi
}
kurang_dari() {
  if [ "${2:-0}" -lt "$3" ]; then echo "   ok    $1 = $2 (< $3)"
  else echo "   FAIL  $1 = ${2:-0} (expected < $3)"; GAGAL=$((GAGAL + 1)); fi
}
memuat() {
  # both -F and -- are needed: a pattern like "->" is read by grep as an option, and a
  # script that fails that way REPORTS RED on correct code.
  if printf '%s' "$2" | grep -qF -- "$3"; then echo "   ok    $1"
  else echo "   FAIL  $1 — does not contain '$3': $(printf '%s' "$2" | head -c 300)"; GAGAL=$((GAGAL + 1)); fi
}

pastikan_bin() {
  if [ ! -x "$BIN" ]; then
    echo "FAIL: binary not found at $BIN"
    echo "  cd $ROOT_ASLI/daemons/drunner && go build -o $BIN ."
    exit 1
  fi
}

# siapkan_root <dir> — builds a fake repo root holding the markers AkarRepo looks for,
# then the fixture unit directory.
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

# siapkan_rt <dir> — a runtime dir that is TRULY empty.
#
# Every script must call it. The crash-loop counter is deliberately read from the
# PERSISTENT history — an in-memory counter restarts from zero on every runner restart,
# so a permanently broken unit would never be declared crashloop while its runner is
# restless too. Consequence for testing: a runtime dir inherited from an earlier run makes
# the threshold hit on the first attempt, and the script then measures yesterday's
# leftovers instead of today's code.
siapkan_rt() {
  rm -rf "$1"
  mkdir -p "$1"
}

# unit_json <root> <slug> <daemon-block-json>
unit_json() {
  local R="$1" slug="$2" blok="$3"
  cat > "$R/daemons/drunner/units.d/$slug.json" <<JSON
{ "slug": "$slug", "daemon": $blok }
JSON
}

# nyalakan_runner <root> <runtime> [extra flags...]
nyalakan_runner() {
  local R="$1" RT="$2"; shift 2
  "$BIN" serve --root "$R" --runtime-dir "$RT" --addr "127.0.0.1:$PORT" \
      --log-dir "$R/storage/logs/drunner" "$@" > "$RT/serve.log" 2>&1 &
  RUNNER_PID=$!
  for _ in $(seq 1 50); do
    if curl -fsS "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1; then return 0; fi
    sleep 0.2
  done
  echo "FAIL: runner did not start. Log:"; cat "$RT/serve.log"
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
# Silent while the unit does not exist yet: tunggu_status calls it repeatedly on a unit
# that is about to appear, and a curl error printed there reads exactly like a failure
# of the script itself.
status_unit() {
  api GET "/units/$1" 2>/dev/null | python3 -c "import json,sys;print(json.load(sys.stdin)['status'])" 2>/dev/null
}

pid_unit() {
  api GET "/units/$1" | python3 -c "import json,sys;print(json.load(sys.stdin).get('pid') or 0)" 2>/dev/null
}

restart_unit() {
  api GET "/units/$1" | python3 -c "import json,sys;print(json.load(sys.stdin).get('restart') or 0)" 2>/dev/null
}

# tunggu_status <slug> <status> <seconds>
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
  if [ "$GAGAL" -eq 0 ]; then echo "RESULT: green"; exit 0; fi
  echo "RESULT: $GAGAL check(s) FAILED"
  exit 1
}
