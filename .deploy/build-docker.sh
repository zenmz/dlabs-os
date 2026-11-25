#!/usr/bin/env bash
# Build the DLabsOS image in one docker context, optionally pushing to the Gitea registry.
#
# Three tags; only the last is rebuilt when code changes:
#   dlabsos-base:local     OS layer (PHP + extensions + supervisor), no source
#   dlabsos-builder:local  base + Go/Rust/Python/composer
#   dlabsos:latest         the result
# The first two build only if missing; `--toolchain` forces both (use when PHP/Go/Rust change).
# Project dependencies live in BuildKit cache mounts, not in an image.
#
# Other machines pull from the registry instead of rebuilding. The pushed image is the CI
# runner's linux/amd64 build; a Mac (arm64) builds locally, since serving two architectures
# from one build means emulation and Rust under QEMU is far costlier than building natively.
#
# Usage:
#   .deploy/build-docker.sh                      # local build
#   .deploy/build-docker.sh --context homelab --push
#   .deploy/build-docker.sh --toolchain          # rebuild base + builder first
#
# This script never touches credentials. CI publishes via .gitea/workflows/build-image.yml with
# its run token; `--push` from your own machine needs a prior human `docker login git.dlabs.id`.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

REGISTRY="${DLABSOS_REGISTRY:-git.dlabs.id/dlabs-os/core}"
SERVER_REGISTRY="${DLABSOS_SERVER_REGISTRY:-git.dlabs.id/dlabs-os/server}"
CTX=""
PUSH=0
TOOLCHAIN=0
SERVER_ONLY=0
LEGACY_ONLY=0

while [ $# -gt 0 ]; do
  case "$1" in
    --context)     CTX="$2"; shift 2 ;;
    --push)        PUSH=1; shift ;;
    --toolchain)   TOOLCHAIN=1; shift ;;
    --server-only) SERVER_ONLY=1; shift ;;
    --legacy-only) LEGACY_ONLY=1; shift ;;
    *) echo "Unknown argument: $1" >&2; exit 1 ;;
  esac
done

ctx_flag=()
[ -n "$CTX" ] && ctx_flag=(--context "$CTX")

log() { printf '\n\033[1;36m[build-docker]\033[0m %s\n' "$1"; }

ada() {
  docker ${ctx_flag[@]+"${ctx_flag[@]}"} image inspect "$1" >/dev/null 2>&1
}

if [ "$LEGACY_ONLY" != 1 ]; then
  log "DLabsOS Native Server image (context: ${CTX:-local})"
  docker ${ctx_flag[@]+"${ctx_flag[@]}"} build -t dlabsos-server:latest -f Dockerfile.server .
fi

if [ "$SERVER_ONLY" != 1 ]; then
  if [ "$TOOLCHAIN" = 1 ] || ! ada dlabsos-base:local || ! ada dlabsos-builder:local; then
    log "Base image: OS layer (context: ${CTX:-local})"
    docker ${ctx_flag[@]+"${ctx_flag[@]}"} build -t dlabsos-base:local \
      -f .deploy/docker/Dockerfile.base .deploy/docker

    log "Builder image: base + toolchain (context: ${CTX:-local})"
    docker ${ctx_flag[@]+"${ctx_flag[@]}"} build -t dlabsos-builder:local \
      -f .deploy/docker/Dockerfile.builder .deploy/docker
  fi

  log "DLabsOS Legacy image (context: ${CTX:-local})"
  docker ${ctx_flag[@]+"${ctx_flag[@]}"} build -t dlabsos:latest -f Dockerfile .
fi

if [ "$PUSH" = 1 ]; then
  TAG="$(git rev-parse --short HEAD)"
  if [ "$LEGACY_ONLY" != 1 ]; then
    log "Pushing native server to ${SERVER_REGISTRY} (:latest and :${TAG})"
    for t in latest "$TAG"; do
      docker ${ctx_flag[@]+"${ctx_flag[@]}"} tag dlabsos-server:latest "${SERVER_REGISTRY}:${t}"
      docker ${ctx_flag[@]+"${ctx_flag[@]}"} push "${SERVER_REGISTRY}:${t}"
    done
  fi
  if [ "$SERVER_ONLY" != 1 ]; then
    log "Pushing legacy core to ${REGISTRY} (:latest and :${TAG})"
    for t in latest "$TAG"; do
      docker ${ctx_flag[@]+"${ctx_flag[@]}"} tag dlabsos:latest "${REGISTRY}:${t}"
      docker ${ctx_flag[@]+"${ctx_flag[@]}"} push "${REGISTRY}:${t}"
    done
  fi
fi

log "Done"
