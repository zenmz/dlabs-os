#!/usr/bin/env bash
# Full-desktop container entrypoint (P2P testing): a Linux-native version of the Laravel setup in
# bin/install.sh. Also prepares daemon dirs (p2pd identity persists in a volume) and requires
# P2P_ALLOW_ORIGIN before supervisord starts p2pd (see supervisord.conf).
set -euo pipefail

# The base image usually has no populated /etc/machine-id, and without it
# `App\KeyVault\MachineId\LinuxMachineId::current()` fails, breaking key:generate and every
# root ceremony/unlock.
#
# The value is stored in /app/storage (named volume), not just /etc/machine-id: /etc is in the
# container's writable layer, so any recreate (even `up --force-recreate`) would mint a new one.
# All KeyVault envelopes are machine-bound to it; after a change they cannot be unlocked and the
# error looks like a wrong passphrase. DLABSOS_MACHINE_ID overrides both.
MACHINE_ID_STORE=/app/storage/machine-id
mkdir -p /app/storage

if [[ -n "${DLABSOS_MACHINE_ID:-}" ]]; then
    printf '%s\n' "$DLABSOS_MACHINE_ID" > "$MACHINE_ID_STORE"
elif [[ ! -s "$MACHINE_ID_STORE" ]]; then
    if [[ -s /etc/machine-id ]]; then
        # Container older than this store: adopt the value in use, since minting a new one would kill the keys.
        cp /etc/machine-id "$MACHINE_ID_STORE"
    else
        (command -v dbus-uuidgen >/dev/null 2>&1 && dbus-uuidgen) > "$MACHINE_ID_STORE" \
            || openssl rand -hex 16 > "$MACHINE_ID_STORE"
    fi
fi

cp "$MACHINE_ID_STORE" /etc/machine-id
echo "[entrypoint] machine-id: $(cat /etc/machine-id) (from $MACHINE_ID_STORE)"

cd /app

if [[ ! -f .env ]]; then
    cp .deploy/docker/.env.docker .env
    echo "[entrypoint] .env created from .deploy/docker/.env.docker"
fi

if ! grep -q '^APP_KEY=base64:' .env; then
    php artisan key:generate --force --ansi
fi

php artisan package:discover --ansi

mkdir -p database
touch database/database.sqlite

php artisan migrate --force
php artisan config:clear

# Genesis RootPolicy: without it `root_keys` is empty and root-authored events fail closed (no cert
# verifies, no license lands). Seeds only PUBLIC keys + threshold; idempotent, exit 0 when there is
# no genesis (see LicenseRootPolicySeedCommand).
php artisan license:root-policy:seed

mkdir -p storage/daemons/p2p storage/daemons/metrics storage/daemons/ai-chat
chown -R www-data:www-data database storage bootstrap/cache

# P2P_ALLOW_ORIGIN must come from compose (the host:port the browser uses): the browser fetches
# p2pd directly, so its CORS needs the exact origin; the p2pd default only fits :5758.
: "${P2P_ALLOW_ORIGIN:?P2P_ALLOW_ORIGIN must be set in compose, e.g. http://localhost:15758,http://127.0.0.1:15758}"
export P2P_ALLOW_ORIGIN

echo "[entrypoint] ready, starting supervisord (octane :5758 + queue + p2pd :3040)"
exec /usr/bin/supervisord -c /etc/supervisor/conf.d/supervisord.conf
