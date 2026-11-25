# syntax=docker/dockerfile:1
# Native DLabsOS Server image (Rust-only, Alpine runtime, non-root user dlabs:1000).
# Multi-stage build for minimal attack surface and lightweight deployment.

# --- Stage 1: Build native server binary ---
FROM rust:1.85-alpine AS builder

RUN apk add --no-cache musl-dev pkgconfig openssl-dev openssl-libs-static git gcc g++ make sqlite-dev

WORKDIR /usr/src/dlabs

# Cache dependency builds
COPY Cargo.toml Cargo.lock ./
COPY crates/ ./crates/
COPY apps/ ./apps/
COPY plugins/ ./plugins/
COPY widgets/ ./widgets/

RUN --mount=type=cache,target=/root/.cargo/registry \
    --mount=type=cache,target=/root/.cargo/git \
    --mount=type=cache,target=/usr/src/dlabs/target \
    cargo build --release -p dlabs-server && \
    cp /usr/src/dlabs/target/release/dlabs-server /usr/local/bin/dlabs-server

# --- Stage 2: Minimal native runtime ---
FROM alpine:3.20 AS runtime

RUN apk add --no-cache ca-certificates tzdata sqlite-libs libgcc

# Run as non-root user dlabs (uid=1000, gid=1000)
RUN addgroup -g 1000 dlabs && \
    adduser -u 1000 -G dlabs -s /bin/sh -D dlabs

WORKDIR /app

RUN mkdir -p /app/storage /app/database /app/config /app/logs && \
    chown -R dlabs:dlabs /app

COPY --from=builder /usr/local/bin/dlabs-server /usr/local/bin/dlabs-server

USER dlabs:dlabs

ENV DLABS_HOST=0.0.0.0 \
    DLABS_PORT_CORE=5758 \
    DLABS_DATA_DIR=/app/storage \
    DLABS_NO_SIDECARS=1

EXPOSE 5758 3040 3030

ENTRYPOINT ["/usr/local/bin/dlabs-server"]
CMD ["--profile", "production", "--bind", "0.0.0.0", "--no-sidecars"]
