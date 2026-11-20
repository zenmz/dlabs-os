# syntax=docker/dockerfile:1
# BUILDER image: dlabsos-base plus the Go, Rust and Python toolchains. PHP is needed too: the
# root Dockerfile's `deps` stage builds daemons via `php artisan daemon:build`, which reads build
# steps from each package manifest, so toolchain and manifest interpreter must sit together.
#
# FROM dlabsos-base inherits PHP and the OS layer, so compile and runtime glibc match structurally.
#
# Build once, or whenever a toolchain version here changes:
#   docker build -t dlabsos-builder:local -f .deploy/docker/Dockerfile.builder .deploy/docker

FROM dlabsos-base:local

ARG GO_VERSION=1.23.4
ARG RUST_VERSION=stable

# ca-certificates, curl, git and composer are NOT listed: base already has them (runtime needs them too).
RUN apt-get update && apt-get install -y --no-install-recommends \
        build-essential pkg-config \
        python3 python3-venv python3-pip \
    && rm -rf /var/lib/apt/lists/*

# Go: official tarball. `dpkg --print-architecture` (amd64/arm64) matches Go's release naming, so no buildx/TARGETARCH needed.
RUN ARCH="$(dpkg --print-architecture)" \
    && curl -fsSL "https://go.dev/dl/go${GO_VERSION}.linux-${ARCH}.tar.gz" -o /tmp/go.tgz \
    && tar -C /usr/local -xzf /tmp/go.tgz \
    && rm /tmp/go.tgz

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | \
        sh -s -- -y --profile minimal --default-toolchain "${RUST_VERSION}"

# PATH must include what DaemonManager::buildPath() looks for (/usr/local/go/bin and $HOME/.cargo/bin).
ENV PATH="/usr/local/go/bin:/root/go/bin:/root/.cargo/bin:${PATH}"

WORKDIR /app
