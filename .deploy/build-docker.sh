#!/usr/bin/env bash
# Build image "builder" + "deps" (dlabsos-builder, dlabsos-deps-assets,
# dlabsos-deps-daemons, dlabsos-deps) — layer MAHAL & jarang berubah dari
# pipeline 3-image di .deploy/docker/ (lihat README.md di situ untuk kenapa
# 3 image, bukan 2). Cukup diulang saat lockfile dependency berubah
# (composer.lock/package-lock.json/Cargo.lock/go.sum/requirements.txt).
#
# TIDAK membangun image "desktop" (dlabsos:latest) — itu "update cepat" yang
# diulang tiap iterasi kode via `docker compose build`, bukan skrip ini.
#
# Pipeline: LOCAL (verifikasi dulu) → HOMELAB + VPS p2ptest PARALEL. "Kirim ke
# p2ptest" di sini = build ULANG per docker context (bukan docker save/scp/load)
# — dua context itu daemon terpisah tanpa registry bersama; `docker --context
# <ctx> build` mengirim build CONTEXT (source) ke daemon remote lalu build di
# sana. Hasil akhir identik, tanpa perlu registry. Trade-off yang diterima:
# compile ulang per-host, bukan sekali-lalu-disalin.
#
# Pakai: .deploy/build-docker.sh [local|homelab|p2ptest|all]
#   (default: all — local dulu berurutan, lalu homelab & p2ptest PARALEL)
#
# Env override: HOMELAB_CTX (default homelab), P2PTEST_CTX (default p2ptest) —
# nama docker context, lihat `docker context ls`.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

DOCKER_DIR=".deploy/docker"
HOMELAB_CTX="${HOMELAB_CTX:-homelab}"
P2PTEST_CTX="${P2PTEST_CTX:-p2ptest}"

log() { printf '\n\033[1;36m[build-docker]\033[0m %s\n' "$1"; }

# Bangun builder + 3 target deps di docker context tertentu (kosong = lokal).
build_stage() {
  local ctx="$1"
  local label="${ctx:-local}"
  local ctx_flag=()
  [ -n "$ctx" ] && ctx_flag=(--context "$ctx")

  log "Build builder image (context: $label)"
  docker ${ctx_flag[@]+"${ctx_flag[@]}"} build -t dlabsos-builder:local \
    -f "$DOCKER_DIR/Dockerfile.builder" "$DOCKER_DIR"

  log "Build deps image — assets-deps (context: $label)"
  docker ${ctx_flag[@]+"${ctx_flag[@]}"} build -t dlabsos-deps-assets:local \
    -f "$DOCKER_DIR/Dockerfile.deps" --target assets-deps .

  log "Build deps image — daemon-deps (context: $label)"
  docker ${ctx_flag[@]+"${ctx_flag[@]}"} build -t dlabsos-deps-daemons:local \
    -f "$DOCKER_DIR/Dockerfile.deps" --target daemon-deps .

  log "Build deps image — deps (context: $label)"
  docker ${ctx_flag[@]+"${ctx_flag[@]}"} build -t dlabsos-deps:local \
    -f "$DOCKER_DIR/Dockerfile.deps" --target deps .

  log "Selesai: builder+deps siap (context: $label)"
}

case "${1:-all}" in
  local)
    build_stage ""
    ;;
  homelab)
    build_stage "$HOMELAB_CTX"
    ;;
  p2ptest)
    build_stage "$P2PTEST_CTX"
    ;;
  all)
    log "=== TAHAP 1: LOCAL ==="
    build_stage ""
    log "=== TAHAP 2+3: HOMELAB ‖ VPS p2ptest (paralel) ==="
    build_stage "$HOMELAB_CTX" &
    pid_homelab=$!
    build_stage "$P2PTEST_CTX" &
    pid_p2ptest=$!
    wait "$pid_homelab" "$pid_p2ptest"
    log "=== SELESAI — builder+deps siap di local, homelab, p2ptest ==="
    log "Lanjut: docker compose build && docker compose up  (image desktop dlabsos:latest, per host/context)"
    ;;
  *)
    echo "Pakai: $0 [local|homelab|p2ptest|all]" >&2
    exit 1
    ;;
esac
