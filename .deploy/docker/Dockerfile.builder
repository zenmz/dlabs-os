# Image BUILDER lokal (Go + Rust + Python) — dibangun sekali, dipakai berkali-kali
# sebagai base compile daemon (p2p/metrics/ai-chat) di Dockerfile.deps (tahap 2 dari
# pipeline 3-image: builder → deps "ready deploy" → Dockerfile.desktop "update
# cepat", lihat README.md). Toolchain jarang berubah; dipisah dari image
# deps/desktop supaya iterasi tes tidak install ulang Go/Rust/Python tiap build.
#
# Build (sekali, atau tiap kali versi toolchain di sini berubah):
#   docker build -t dlabsos-builder:local -f .deploy/docker/Dockerfile.builder .deploy/docker
#
# Base debian:bookworm-slim SENGAJA disamakan dengan base runtime
# (dunglas/frankenphp:php*-bookworm di Dockerfile.desktop) — glibc yang beda antara
# stage compile & stage jalan bisa bikin binary Rust/Go gagal start di container
# runtime ("GLIBC_2.xx not found").

FROM debian:bookworm-slim

ARG GO_VERSION=1.23.4
ARG RUST_VERSION=stable

RUN apt-get update && apt-get install -y --no-install-recommends \
        ca-certificates curl git build-essential pkg-config \
        python3 python3-venv python3-pip \
    && rm -rf /var/lib/apt/lists/*

# Go — tarball resmi. Arch dari `dpkg --print-architecture` (amd64/arm64) kebetulan
# sama persis dengan penamaan rilis Go, jadi jalan otomatis di Apple Silicon (arm64)
# maupun CI Linux amd64 tanpa perlu buildx/TARGETARCH.
RUN ARCH="$(dpkg --print-architecture)" \
    && curl -fsSL "https://go.dev/dl/go${GO_VERSION}.linux-${ARCH}.tar.gz" -o /tmp/go.tgz \
    && tar -C /usr/local -xzf /tmp/go.tgz \
    && rm /tmp/go.tgz

# Rust — rustup, profil minimal (tanpa rust-docs dkk, image lebih ramping).
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | \
        sh -s -- -y --profile minimal --default-toolchain "${RUST_VERSION}"

ENV PATH="/usr/local/go/bin:/root/go/bin:/root/.cargo/bin:${PATH}"

WORKDIR /build
