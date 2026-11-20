#!/usr/bin/env bash
# Entrypoint: throwaway .env + SQLite DB, then hand the ceremony to ceremony-dryrun.php.
set -euo pipefail
cd /app

cp .deploy/docker/.env.docker .env
mkdir -p database storage/framework/cache storage/framework/sessions storage/framework/views storage/logs bootstrap/cache
: > database/database.sqlite

echo "== migrate (throwaway SQLite, inside this container) =="
php artisan migrate --force

php plugins/DMarket/harness/ceremony-dryrun.php
