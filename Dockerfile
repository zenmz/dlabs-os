# syntax=docker/dockerfile:1
# Core image: app + built-in packages + every daemon they declare, run together by supervisord.
# Used via the root docker-compose.yml; see .deploy/docker/README.md.
#
# Build from the repo root:
#   docker build -t dlabsos-base:local    -f .deploy/docker/Dockerfile.base    .deploy/docker
#   docker build -t dlabsos-builder:local -f .deploy/docker/Dockerfile.builder .deploy/docker
#   docker compose build
#
# Dependencies live in BuildKit cache mounts, not a frozen image. Other machines pull the
# finished image from the registry (see .deploy/build-docker.sh).

# --- Stage 1: core source tree + PHP vendor ---
# Separate from the daemon stage so `assets` need not wait for `cargo build --release`.
FROM dlabsos-builder:local AS source
WORKDIR /app

COPY composer.json composer.lock ./
RUN --mount=type=cache,target=/root/.composer/cache \
    composer install --no-dev --no-interaction --prefer-dist --no-scripts

COPY . .
# Build-time only so `php artisan` can boot; the runtime .env comes from the entrypoint.
# bootstrap/cache and storage/framework are dockerignored, so recreate them or package:discover fails.
RUN mkdir -p bootstrap/cache storage/framework/{cache,sessions,views} storage/logs \
    && cp .env.example .env

# Prune non-core packages here, before the classmap, daemon build and assets stage.
# Selected by "protected": true in the manifest (docs/00-reference/10-structure.md), not by name.
RUN php artisan package:prune-noncore

# --- Stage 2: every daemon declared by packages ---
FROM source AS deps
WORKDIR /app

RUN composer dump-autoload --no-dev --optimize --no-scripts

# `daemon:build` reads the "daemon" block of each manifest, same as drunnerd in production,
# so new daemon packages build without touching this file.
# The p2p cargo cache path is explicit because its manifest copies from ./target:
# do not move CARGO_TARGET_DIR.
RUN --mount=type=cache,target=/root/.cargo/registry \
    --mount=type=cache,target=/root/.cache/go-build \
    --mount=type=cache,target=/root/go/pkg/mod \
    --mount=type=cache,target=/root/.cache/pip \
    --mount=type=cache,target=/app/daemons/p2p/target \
    php artisan daemon:build --force

# The build-time .env must not reach runtime: the entrypoint only creates one if absent,
# and a leftover would start the container without APP_KEY or per-peer P2P settings.
RUN rm -f /app/.env

# --- Stage 3: frontend assets (Vite) ---
# plugins/ and widgets/ come from the pruned `source`; pluginLoader.js globs
# plugins/*/frontend/main.js, so whatever is present gets bundled.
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
# The app tree comes whole from `deps`; copying again from the build context would let
# pruned packages back in.
FROM dlabsos-base:local AS runtime
WORKDIR /app

COPY --from=deps /app ./
COPY --from=assets /app/public/build ./public/build
# node_modules ships because packages from other nodes are packed as source and compiled
# here (PluginLifecycle::steps()); install must not depend on the npm registry.
# It includes node_modules/.cache/laravel-vite-plugin/fonts, so builds on offline nodes
# do not need fonts.bunny.net (vite.config.js calls bunny()).
COPY --from=assets /app/node_modules ./node_modules

COPY .deploy/docker/entrypoint.sh /usr/local/bin/entrypoint.sh
COPY .deploy/docker/supervisord.conf /etc/supervisor/conf.d/supervisord.conf
# Caddyfile for the single-origin TLS proxy (opt-in via docker-compose.https.yml).
COPY .deploy/docker/Caddyfile /etc/caddy/Caddyfile

# Daemon venvs and node_modules are pruned from chown: tens of thousands of files that only
# need read+exec (supervisord runs as root). The venv pattern is a glob, so new ones are skipped too.
RUN chmod +x /usr/local/bin/entrypoint.sh \
    && mkdir -p database storage/framework/{cache,sessions,views} storage/logs bootstrap/cache \
    && find /app -path '/app/storage/daemons/*/.venv' -prune \
       -o -path /app/node_modules -prune -o \
       -exec chown -h www-data:www-data {} +

EXPOSE 5758 3040 5443

ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
