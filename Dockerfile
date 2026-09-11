# syntax=docker/dockerfile:1
# DLabsOS — image desktop LENGKAP (deploy multi-peer, uji P2P/DChat & sekitarnya).
# Beda dari daemons/p2p/Dockerfile (uji NAT --network host, daemon v1 lama) — image
# ini isinya app + daemon kernel P2P (p2p) berjalan bareng lewat supervisord,
# dipakai lewat docker-compose.yml di root untuk spin banyak "peer" identik
# (lihat .deploy/docker/README.md).
#
# Ini TAHAP 3 (terakhir) dari pipeline 3-image — "update cepat": FROM tag-tag
# "ready deploy" (tahap 2, lihat .deploy/docker/Dockerfile.deps) yang sudah punya
# vendor/node_modules/cargo-target/go-module-cache/venv sebagai layer image
# sungguhan, lalu cuma REPLACE source code terbaru + rebuild INCREMENTAL (tanpa
# network fetch apa pun, kecuali lockfile berubah — kalau itu terjadi, ulangi
# tahap 2 dulu, lihat .deploy/build-docker.sh). WAJIB build dlabsos-builder:local +
# tiga tag dlabsos-deps-* terlebih dulu (lihat .deploy/docker/README.md untuk
# urutan lengkap).
#
# Build (dari root repo, context = root — butuh composer.json/package.json/daemons/):
#   docker build -t dlabsos:latest -f Dockerfile .
# (docker-compose.yml di root sudah membungkus perintah ini.)
#
# Iterasi harian (ganti kode lalu tes ulang): ULANGI HANYA build tahap ini.
# Composer install jadi no-op (vendor/ sudah ada, lock sama) — cuma
# dump-autoload diulang (murah, app/ baru lengkap sekarang). npm run build
# reuse node_modules/. cargo/go build cuma recompile source milik sendiri,
# reuse objek dependency dari target/module-cache yang sudah warm di tahap 2.

ARG PHP_VERSION=8.4

# --- Stage 1: aset frontend (Vite), FROM tag "ready deploy" tahap 2 ---
FROM dlabsos-deps-assets:local AS assets
WORKDIR /app
COPY . .
RUN npm run build

# --- Stage 2: compile daemon (Go + Rust + Python), FROM tag "ready deploy" tahap 2 ---
FROM dlabsos-deps-daemons:local AS daemons
WORKDIR /build

# p2p (Rust) — pakai profil `dockertest` (Cargo.toml), reuse registry+target
# warm dari dlabsos-deps-daemons:local (incremental, cuma compile crate sendiri).
COPY daemons/p2p/Cargo.toml daemons/p2p/Cargo.lock ./p2p/
COPY daemons/p2p/src ./p2p/src
RUN touch p2p/src/main.rs \
    && cd p2p && cargo build --profile dockertest --locked \
    && mkdir -p /out/p2p && cp target/dockertest/p2pd /out/p2p/p2pd

# metrics (Go) — module cache sudah warm dari tahap 2, cuma compile source sendiri.
COPY daemons/metrics/go.mod daemons/metrics/go.sum ./metrics/
COPY daemons/metrics/*.go ./metrics/
RUN cd metrics && go build -ldflags="-s -w" -o /out/metrics/metricsd .

# ai-chat (Python venv) — venv sudah lengkap dari tahap 2; re-sync idempotent
# (no-op kalau requirements.txt sama dengan yang sudah ter-install).
COPY daemons/ai-chat/requirements.txt ./ai-chat/requirements.txt
RUN /out/ai-chat/.venv/bin/pip install --disable-pip-version-check -r ai-chat/requirements.txt

# dcode/termd (Go) — sama pola dengan metrics.
COPY daemons/dcode/go.mod daemons/dcode/go.sum ./dcode/
COPY daemons/dcode/*.go ./dcode/
RUN cd dcode && go build -ldflags="-s -w" -o /out/dcode/termd .

# dcode-agent (Python venv) — sama pola dengan ai-chat.
COPY daemons/dcode-agent/requirements.txt ./dcode-agent/requirements.txt
RUN /out/dcode-agent/.venv/bin/pip install --disable-pip-version-check -r dcode-agent/requirements.txt

# --- Stage 3: runtime (FrankenPHP + PHP + supervisord + daemon hasil stage 2),
#     FROM tag "ready deploy" tahap 2 (vendor/ sudah ada) ---
FROM dlabsos-deps:local AS runtime
WORKDIR /app

COPY . .
# vendor/ & composer.lock sudah sama dari dlabsos-deps:local -> install jadi
# no-op cepat (tanpa network). dump-autoload diulang karena app/ baru lengkap
# sekarang (classmap optimal), murni lokal (vendor/ sudah ada), tak perlu
# unduh apa pun. --no-scripts WAJIB juga di dump-autoload — tanpa itu
# post-autoload-dump (`package:discover`) jalan sebelum bootstrap/cache dibuat
# (baris mkdir di bawah), gagal "directory must be present and writable".
RUN composer install --no-dev --no-interaction --prefer-dist --no-scripts \
    && composer dump-autoload --no-dev --optimize --no-scripts

COPY --from=assets /app/public/build ./public/build

# Binary daemon — path {RUNTIME} = storage/daemons/{slug}, sama konvensi yang dibaca
# app/Support/DaemonManager.php di produksi (lihat daemons/p2p/manifest.json dkk).
COPY --from=daemons /out/p2p/p2pd storage/daemons/p2p/p2pd
COPY --from=daemons /out/metrics/metricsd storage/daemons/metrics/metricsd
COPY --from=daemons /out/ai-chat/.venv storage/daemons/ai-chat/.venv
COPY --from=daemons /out/dcode/termd storage/daemons/dcode/termd
COPY --from=daemons /out/dcode-agent/.venv storage/daemons/dcode-agent/.venv
RUN chmod +x storage/daemons/p2p/p2pd storage/daemons/metrics/metricsd storage/daemons/dcode/termd

COPY .deploy/docker/entrypoint.sh /usr/local/bin/entrypoint.sh
COPY .deploy/docker/supervisord.conf /etc/supervisor/conf.d/supervisord.conf
# Caddyfile untuk reverse proxy TLS satu-origin (program supervisor `caddy`, opt-in
# via docker-compose.https.yml) — aktifkan secure context call di akses remote.
COPY .deploy/docker/Caddyfile /etc/caddy/Caddyfile
RUN chmod +x /usr/local/bin/entrypoint.sh \
    && mkdir -p database storage/framework/{cache,sessions,views} storage/logs bootstrap/cache \
       storage/daemons/p2p storage/daemons/metrics storage/daemons/ai-chat \
       storage/daemons/dcode storage/daemons/dcode-agent \
    && find /app \
       -path /app/storage/daemons/ai-chat/.venv -prune -o \
       -path /app/storage/daemons/dcode-agent/.venv -prune -o \
       -exec chown -h www-data:www-data {} +
# venv Python (.venv ai-chat/dcode-agent, ~680MB/15rb file gabungan — jauh lebih
# besar dari vendor/ yang cuma 55MB/8rb file) di-PRUNE dari chown -R: python
# cuma butuh baca+eksekusi untuk jalan, bukan tulis, jadi tak perlu ownership
# www-data — memangkas mayoritas waktu chown yang sebelumnya jadi bottleneck
# utama build tahap 3 (~245s dari total ~370s).

EXPOSE 5758 3040 5443

ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
