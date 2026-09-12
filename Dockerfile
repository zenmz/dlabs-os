# syntax=docker/dockerfile:1
# DLabsOS — image desktop lengkap: app + seluruh daemon yang dideklarasikan paket
# terpasang, dijalankan bareng lewat supervisord (pengganti launchd produksi).
# Dipakai lewat docker-compose.yml di root untuk menyalakan satu atau beberapa
# "peer" identik; lihat .deploy/docker/README.md.
#
# Build (dari akar repo — butuh composer.json/package.json/daemons/plugins/widgets):
#   docker build -t dlabsos-base:local    -f .deploy/docker/Dockerfile.base    .deploy/docker
#   docker build -t dlabsos-builder:local -f .deploy/docker/Dockerfile.builder .deploy/docker
#   docker compose build
#
# Dependency TIDAK dibekukan jadi image tersendiri; ia tinggal di cache mount
# BuildKit, yang bertahan antar-build di mesin yang sama. Mesin lain menarik image
# jadinya dari registry, bukan membangun ulang (lihat .deploy/build-docker.sh).

# --- Stage 1: aset frontend (Vite) ---
FROM node:24-bookworm-slim AS assets
WORKDIR /app
COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci
COPY . .
RUN npm run build

# --- Stage 2: vendor PHP + seluruh daemon ---
FROM dlabsos-builder:local AS deps
WORKDIR /app

# packages/ WAJIB ikut sebelum install — ada dependency "path" lokal yang
# di-resolve composer dari sini, bukan Packagist.
COPY composer.json composer.lock ./
COPY packages/ ./packages/
RUN --mount=type=cache,target=/root/.composer/cache \
    composer install --no-dev --no-interaction --prefer-dist --no-scripts

COPY . .
# .env dibutuhkan supaya `php artisan` bisa boot di sini; yang dipakai container
# nanti dibuat entrypoint dari .deploy/docker/.env.docker, bukan yang ini.
# bootstrap/cache & storage/framework di-exclude .dockerignore (manifest discovery
# host tak boleh ikut), jadi dibuat ulang kosong — tanpanya package:discover gagal.
RUN mkdir -p bootstrap/cache storage/framework/{cache,sessions,views} storage/logs \
    && cp .env.example .env \
    && composer dump-autoload --no-dev --optimize --no-scripts

# Daftar daemon TIDAK ditulis di sini. `daemon:build` membacanya dari blok "daemon"
# tiap manifest — sama persis dengan yang dibaca drunnerd di produksi — lalu menaruh
# artefaknya di storage/daemons/{slug}. Paket ber-daemon yang ditambahkan ke repo
# ikut terbangun tanpa Dockerfile ini disentuh.
#
# Cache mount cargo menyebut path target p2p secara konkret karena manifestnya
# menyalin hasil dari ./target — CARGO_TARGET_DIR tak boleh dipindah, salinannya
# akan meleset. Daemon Rust baru tetap terbangun, hanya tanpa cache.
RUN --mount=type=cache,target=/root/.cargo/registry \
    --mount=type=cache,target=/root/.cache/go-build \
    --mount=type=cache,target=/root/go/pkg/mod \
    --mount=type=cache,target=/root/.cache/pip \
    --mount=type=cache,target=/app/daemons/p2p/target \
    php artisan daemon:build --force

# --- Stage 3: runtime (dlabsos-base + supervisord) ---
FROM dlabsos-base:local AS runtime
WORKDIR /app

COPY . .
COPY --from=deps /app/vendor ./vendor
COPY --from=deps /app/storage/daemons ./storage/daemons
COPY --from=assets /app/public/build ./public/build

COPY .deploy/docker/entrypoint.sh /usr/local/bin/entrypoint.sh
COPY .deploy/docker/supervisord.conf /etc/supervisor/conf.d/supervisord.conf
# Caddyfile untuk reverse proxy TLS satu-origin (program supervisor `caddy`, opt-in
# lewat docker-compose.https.yml) — mengaktifkan secure context di akses remote.
COPY .deploy/docker/Caddyfile /etc/caddy/Caddyfile

# venv Python daemon di-PRUNE dari chown: python cuma butuh baca+eksekusi, dan
# venv-nya berisi ribuan file — memangkasnya menghilangkan bottleneck terbesar
# stage ini. Polanya glob, jadi venv daemon baru ikut terlewati sendiri.
RUN chmod +x /usr/local/bin/entrypoint.sh \
    && mkdir -p database storage/framework/{cache,sessions,views} storage/logs bootstrap/cache \
    && find /app -path '/app/storage/daemons/*/.venv' -prune -o \
       -exec chown -h www-data:www-data {} +

EXPOSE 5758 3040 5443

ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
