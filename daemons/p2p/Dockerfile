# p2pd — Linux image for the 2-machine NAT test (run on a box/VM on a DIFFERENT NETWORK
# from your laptop; Docker on one host does not measure NAT).
#
# Build : docker build -t p2pd -f daemons/p2p/Dockerfile .
# Run   : docker run --rm --network host p2pd
#         (--network host is required: iroh needs the host network; a bridge means double NAT.)
# Measure: from the box itself →
#         curl 127.0.0.1:3040/identity                    # this box's endpoint_id
#         curl -XPOST 127.0.0.1:3040/connect -H 'content-type: application/json' \
#              -d '{"peer":"<endpoint_id_laptop>","timeout_secs":25}'
#         → check the "path" field: "direct" (hole-punch worked) vs "relay" (fallback).

FROM rust:1-slim AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/root/.cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release -p dlabs-p2p --bin p2pd && cp target/release/p2pd /usr/local/bin/p2pd

FROM debian:trixie-slim
# ca-certificates: iroh needs TLS to the n0 relay/discovery.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /usr/local/bin/p2pd /usr/local/bin/p2pd
# Persist identity in a volume for a stable id across runs: -v p2pid:/data
VOLUME ["/data"]
ENTRYPOINT ["/usr/local/bin/p2pd", "--addr", "127.0.0.1:3040", "--identity", "/data/identity.key"]
