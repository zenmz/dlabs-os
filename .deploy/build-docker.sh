#!/usr/bin/env bash
# Bangun image DLabsOS di satu docker context, opsional dorong ke registry Gitea.
#
# Tiga tag, dan hanya yang terakhir diulang saat kode berubah:
#   dlabsos-base:local     lapisan OS (PHP + ekstensi + supervisor), tanpa source
#   dlabsos-builder:local  base + Go/Rust/Python/composer
#   dlabsos:latest         hasil
# Dua yang pertama dibangun hanya kalau belum ada di mesin ini; `--toolchain` memaksa
# keduanya dibangun ulang, dipakai saat versi PHP/Go/Rust diganti.
# Dependency project TIDAK dibekukan jadi image; ia tinggal di cache mount BuildKit.
#
# Mesin lain TIDAK perlu membangun ulang: registry menyimpan hasil untuk ditarik.
# Yang didorong ke registry adalah build linux/amd64 dari runner CI; Mac (arm64)
# membangun lokal untuk dirinya sendiri. Melayani dua arsitektur dari satu build
# berarti emulasi, dan mengompilasi Rust di QEMU jauh lebih mahal daripada
# membangun native di dua tempat.
#
# Pakai:
#   .deploy/build-docker.sh                      # build lokal
#   .deploy/build-docker.sh --context homelab --push
#   .deploy/build-docker.sh --toolchain          # bangun ulang base + builder dulu
#
# Skrip ini tak menyentuh kredensial. Jalur terbitnya CI
# (.gitea/workflows/build-image.yml, ADR-020), yang login sendiri dengan token run;
# `--push` dari mesin sendiri menuntut `docker login git.dlabs.id` dijalankan manusia
# lebih dulu.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

REGISTRY="${DLABSOS_REGISTRY:-git.dlabs.id/dlabs-os/core}"
CTX=""
PUSH=0
TOOLCHAIN=0

while [ $# -gt 0 ]; do
  case "$1" in
    --context) CTX="$2"; shift 2 ;;
    --push)    PUSH=1; shift ;;
    --toolchain) TOOLCHAIN=1; shift ;;
    *) echo "Argumen tak dikenal: $1" >&2; exit 1 ;;
  esac
done

ctx_flag=()
[ -n "$CTX" ] && ctx_flag=(--context "$CTX")

log() { printf '\n\033[1;36m[build-docker]\033[0m %s\n' "$1"; }

ada() {
  docker ${ctx_flag[@]+"${ctx_flag[@]}"} image inspect "$1" >/dev/null 2>&1
}

if [ "$TOOLCHAIN" = 1 ] || ! ada dlabsos-base:local || ! ada dlabsos-builder:local; then
  log "Image base — lapisan OS (context: ${CTX:-local})"
  docker ${ctx_flag[@]+"${ctx_flag[@]}"} build -t dlabsos-base:local \
    -f .deploy/docker/Dockerfile.base .deploy/docker

  log "Image builder — base + toolchain (context: ${CTX:-local})"
  docker ${ctx_flag[@]+"${ctx_flag[@]}"} build -t dlabsos-builder:local \
    -f .deploy/docker/Dockerfile.builder .deploy/docker
fi

log "Image DLabsOS (context: ${CTX:-local})"
docker ${ctx_flag[@]+"${ctx_flag[@]}"} build -t dlabsos:latest -f Dockerfile .

if [ "$PUSH" = 1 ]; then
  TAG="$(git rev-parse --short HEAD)"
  log "Dorong ke ${REGISTRY} (:latest dan :${TAG})"
  for t in latest "$TAG"; do
    docker ${ctx_flag[@]+"${ctx_flag[@]}"} tag dlabsos:latest "${REGISTRY}:${t}"
    docker ${ctx_flag[@]+"${ctx_flag[@]}"} push "${REGISTRY}:${t}"
  done
fi

log "Selesai"
