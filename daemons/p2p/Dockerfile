# p2pd — image Linux untuk tes NAT 2-mesin (jalankan di box/VM di JARINGAN BERBEDA
# dari laptopmu; Docker di satu host TIDAK mengukur NAT — dua container berbagi IP
# publik yang sama = kasus degenerate).
#
# Build : docker build -t p2pd daemons/p2p
# Jalan : docker run --rm --network host p2pd
#         (--network host WAJIB: iroh butuh jaringan host langsung; bridge = double-NAT,
#          memperburuk hole-punch. --addr 127.0.0.1:3040 → curl dari shell box yang sama.)
# Ukur  : docker exec / dari host box →
#         curl 127.0.0.1:3040/identity                    # ambil endpoint_id box ini
#         curl -XPOST 127.0.0.1:3040/connect -H 'content-type: application/json' \
#              -d '{"peer":"<endpoint_id_laptop>","timeout_secs":25}'
#         → cek field "path": "direct" (hole-punch sukses) vs "relay" (fallback).

FROM rust:1-slim AS build
WORKDIR /src
# Cache dependency: copy manifest dulu, build deps, baru source. Sejak `terowongan` jadi
# crate sendiri, SELURUH anggota workspace harus ada di tahap stub — manifest root
# menyebut mereka, dan cargo menolak workspace yang anggotanya tak ada.
COPY Cargo.toml Cargo.lock* ./
COPY terowongan/Cargo.toml terowongan/
COPY terowongand/Cargo.toml terowongand/
RUN mkdir -p src terowongan/src terowongand/src \
    && echo 'fn main(){}' > src/main.rs \
    && : > terowongan/src/lib.rs \
    && echo 'fn main(){}' > terowongand/src/main.rs \
    && cargo build --release || true
COPY src ./src
COPY terowongan/src ./terowongan/src
COPY terowongand/src ./terowongand/src
# Sentuh source supaya cargo rebuild dgn source asli (bukan stub cache).
RUN touch src/main.rs terowongan/src/lib.rs terowongand/src/main.rs \
    && cargo build --release -p p2pd

FROM debian:trixie-slim
# ca-certificates: iroh butuh TLS ke relay/discovery n0 (https).
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/p2pd /usr/local/bin/p2pd
# Identity persist di volume kalau mau id stabil antar-run: -v p2pid:/data
VOLUME ["/data"]
ENTRYPOINT ["/usr/local/bin/p2pd", "--addr", "127.0.0.1:3040", "--identity", "/data/identity.key"]
