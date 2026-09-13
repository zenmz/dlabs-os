# syntax=docker/dockerfile:1
# DLabsOS — image core: app + paket bawaan + seluruh daemon yang dideklarasikan
# paket-paket itu, dijalankan bareng lewat supervisord (pengganti launchd
# produksi). Dipakai lewat docker-compose.yml di root untuk menyalakan satu atau
# beberapa "peer" identik; lihat .deploy/docker/README.md.
#
# Build (dari akar repo — butuh composer.json/package.json/daemons/plugins/widgets):
#   docker build -t dlabsos-base:local    -f .deploy/docker/Dockerfile.base    .deploy/docker
#   docker build -t dlabsos-builder:local -f .deploy/docker/Dockerfile.builder .deploy/docker
#   docker compose build
#
# Dependency TIDAK dibekukan jadi image tersendiri; ia tinggal di cache mount
# BuildKit, yang bertahan antar-build di mesin yang sama. Mesin lain menarik image
# jadinya dari registry, bukan membangun ulang (lihat .deploy/build-docker.sh).

# --- Stage 1: pohon sumber core + vendor PHP ---
# Dipisah dari stage daemon supaya `assets` tak perlu menunggu `cargo build --release`
# selesai: yang dibutuhkannya cuma pohon yang sudah dipangkas, dan itu selesai di sini.
FROM dlabsos-builder:local AS source
WORKDIR /app

COPY composer.json composer.lock ./
RUN --mount=type=cache,target=/root/.composer/cache \
    composer install --no-dev --no-interaction --prefer-dist --no-scripts

COPY . .
# .env dibutuhkan supaya `php artisan` bisa boot di sini; yang dipakai container
# nanti dibuat entrypoint dari .deploy/docker/.env.docker, bukan yang ini.
# bootstrap/cache & storage/framework di-exclude .dockerignore (manifest discovery
# host tak boleh ikut), jadi dibuat ulang kosong — tanpanya package:discover gagal.
RUN mkdir -p bootstrap/cache storage/framework/{cache,sessions,views} storage/logs \
    && cp .env.example .env

# Paket non-core dibuang DI SINI, sebelum classmap disusun, sebelum daemon
# dibangun, dan sebelum stage assets mengambil plugins/+widgets/ dari stage ini.
# Penanda tunggalnya "protected": true di manifest (ADR-016/119) — bukan daftar
# nama di berkas ini. Yang dibuang dicetak ke log build.
RUN php artisan package:prune-noncore

# --- Stage 2: seluruh daemon yang dideklarasikan paket ---
FROM source AS deps
WORKDIR /app

RUN composer dump-autoload --no-dev --optimize --no-scripts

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

# .env di atas hanya alat supaya `php artisan` bisa boot saat build. Ia TIDAK boleh
# ikut ke runtime: entrypoint membuat .env dari .deploy/docker/.env.docker hanya kalau
# belum ada, jadi sisa berkas ini akan membuat container jalan tanpa APP_KEY & tanpa
# setelan P2P per-peer.
RUN rm -f /app/.env

# --- Stage 3: aset frontend (Vite) ---
# plugins/ & widgets/ diambil dari `source` yang SUDAH dipangkas: pluginLoader.js
# memakai import.meta.glob('plugins/*/frontend/main.js'), jadi paket apa pun yang
# hadir di sini ikut terbundel ke public/build tanpa satu baris pun menyebutnya.
FROM node:24-bookworm-slim AS assets
WORKDIR /app
COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci
COPY --from=source /app/plugins ./plugins
COPY --from=source /app/widgets ./widgets
COPY resources/ ./resources/
COPY vite.config.js ./
RUN npm run build

# --- Stage 4: runtime (dlabsos-base + supervisord) ---
# Pohon app datang UTUH dari `deps`, bukan disalin ulang dari konteks build —
# jalur kedua berarti paket yang baru dipangkas bisa masuk lagi lewat pintu
# belakang.
FROM dlabsos-base:local AS runtime
WORKDIR /app

COPY --from=deps /app ./
COPY --from=assets /app/public/build ./public/build
# node_modules ikut ke runtime karena `npm run build` di node ini adalah jalur
# NYATA, bukan sisa build: paket yang dikirim dari node lain di-pack sebagai source
# dan di-compile di sini (PluginLifecycle::steps()). Disalin dari `assets` alih-alih
# `npm ci` saat pemasangan — pemasangan tak boleh bergantung pada registry npm yang
# terjangkau, dan versinya wajib sama dengan yang membangun public/build di image.
# Ikut terbawa: node_modules/.cache/laravel-vite-plugin/fonts, hasil `npm run build`
# di stage ini. Itu yang membuat build di node tujuan tak perlu menjangkau
# fonts.bunny.net — vite.config.js memanggil bunny() dan tanpa cache itu build
# gagal di node tanpa internet.
COPY --from=assets /app/node_modules ./node_modules

COPY .deploy/docker/entrypoint.sh /usr/local/bin/entrypoint.sh
COPY .deploy/docker/supervisord.conf /etc/supervisor/conf.d/supervisord.conf
# Caddyfile untuk reverse proxy TLS satu-origin (program supervisor `caddy`, opt-in
# lewat docker-compose.https.yml) — mengaktifkan secure context di akses remote.
COPY .deploy/docker/Caddyfile /etc/caddy/Caddyfile

# venv Python daemon dan node_modules di-PRUNE dari chown: keduanya cuma butuh
# baca+eksekusi, dan masing-masing berisi puluhan ribu file — memangkasnya
# menghilangkan bottleneck terbesar stage ini. Seluruh proses supervisord jalan
# sebagai root (`user=root`), jadi `npm run build` tak butuh kepemilikan www-data.
# Pola venv-nya glob, jadi venv daemon baru ikut terlewati sendiri.
RUN chmod +x /usr/local/bin/entrypoint.sh \
    && mkdir -p database storage/framework/{cache,sessions,views} storage/logs bootstrap/cache \
    && find /app -path '/app/storage/daemons/*/.venv' -prune \
       -o -path /app/node_modules -prune -o \
       -exec chown -h www-data:www-data {} +

EXPOSE 5758 3040 5443

ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
