#!/usr/bin/env bash
# Entrypoint image dry-run root ceremony — siapkan .env + DB SQLite throwaway
# (di dalam container, dibuang bareng container via `docker run --rm`), lalu
# serahkan logika ceremony ke ceremony-dryrun.php (bahasa PHP, bukan bash,
# supaya bisa panggil langsung kelas produksi RootShareEnvelope/RootCeremonyDraft/
# RootCeremonyAggregator/RootCeremonyPublisher tanpa parsing stdout artisan).
set -euo pipefail
cd /app

cp .deploy/docker/.env.docker .env
mkdir -p database storage/framework/cache storage/framework/sessions storage/framework/views storage/logs bootstrap/cache
: > database/database.sqlite

echo "== migrate (SQLite throwaway, isi container ini) =="
php artisan migrate --force

php plugins/DMarket/harness/ceremony-dryrun.php
