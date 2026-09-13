# syntax=docker/dockerfile:1
# Image BUILDER — dlabsos-base ditambah toolchain Go, Rust, dan Python. PHP-nya bukan pelengkap: stage `deps` di Dockerfile akar membangun
# daemon lewat `php artisan daemon:build`, yang membaca langkah build dari manifest
# tiap paket. Toolchain dan penafsir manifest harus berada di satu tempat.
#
# FROM dlabsos-base: PHP dan lapisan OS-nya diwarisi, jadi glibc stage compile dan
# stage runtime sama secara struktur — bukan karena dua berkas kebetulan menyebut base
# yang sama.
#
# Dibangun sekali, atau tiap kali versi toolchain di sini berganti:
#   docker build -t dlabsos-builder:local -f .deploy/docker/Dockerfile.builder .deploy/docker

FROM dlabsos-base:local

ARG GO_VERSION=1.23.4
ARG RUST_VERSION=stable

# ca-certificates, curl, git, dan composer TIDAK didaftar di sini — base sudah
# membawanya (runtime ikut butuh: `npm ci`/`composer dump-autoload` saat memasang
# paket kiriman, dan `git clone` repo project). Menyebutnya dua kali berarti dua
# tempat yang bisa menyimpang.
RUN apt-get update && apt-get install -y --no-install-recommends \
        build-essential pkg-config \
        python3 python3-venv python3-pip \
    && rm -rf /var/lib/apt/lists/*

# Go — tarball resmi. Arch dari `dpkg --print-architecture` (amd64/arm64) kebetulan
# sama persis dengan penamaan rilis Go, jadi jalan di Apple Silicon maupun CI amd64
# tanpa perlu buildx/TARGETARCH.
RUN ARCH="$(dpkg --print-architecture)" \
    && curl -fsSL "https://go.dev/dl/go${GO_VERSION}.linux-${ARCH}.tar.gz" -o /tmp/go.tgz \
    && tar -C /usr/local -xzf /tmp/go.tgz \
    && rm /tmp/go.tgz

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | \
        sh -s -- -y --profile minimal --default-toolchain "${RUST_VERSION}"

# Urutan PATH ini harus memuat apa yang dicari DaemonManager::buildPath(): ia
# menyusun PATH-nya sendiri dari /usr/local/go/bin dan $HOME/.cargo/bin, lalu
# menambahkan PATH proses di belakangnya.
ENV PATH="/usr/local/go/bin:/root/go/bin:/root/.cargo/bin:${PATH}"

WORKDIR /app
