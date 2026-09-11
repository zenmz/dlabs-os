#!/usr/bin/env bash
# Entrypoint container desktop-lengkap (P2P testing). Reimplementasi bagian
# Laravel-setup dari bin/install.sh secara Linux-native, sama pola dengan
# docker/entrypoint.sh (uji-install) — beda: di sini juga siapkan dir daemon
# (identity p2pd persist di volume) & wajibkan P2P_ALLOW_ORIGIN terisi sebelum
# supervisord start p2pd (lihat supervisord.desktop.conf).
set -euo pipefail

# Image base biasanya TIDAK datang dengan /etc/machine-id terisi (beda dari host
# Linux asli yang selalu punya ini sejak install) — tanpa ini,
# `DLabs\DMarketLicensingKit\KeyVault\MachineId\LinuxMachineId::current()` gagal
# "Gagal membaca machine-id dari /etc/machine-id", bikin `key:generate`/root
# ceremony/unlock APAPUN gagal duluan sebelum sempat coba apa-apa. Seed sekali,
# idempoten (skip kalau sudah ada isinya) — nilai TIDAK perlu match host asli,
# cuma perlu stabil selama volume container ini hidup (machine-bound wrap key
# terikat ke nilai ini, ganti nilai = key lama tak bisa dibuka lagi).
if [[ ! -s /etc/machine-id ]]; then
    (command -v dbus-uuidgen >/dev/null 2>&1 && dbus-uuidgen) > /etc/machine-id \
        || openssl rand -hex 16 > /etc/machine-id
    echo "[entrypoint] /etc/machine-id di-seed ($(cat /etc/machine-id))"
fi

cd /app

if [[ ! -f .env ]]; then
    cp .deploy/docker/.env.docker .env
    echo "[entrypoint] .env dibuat dari .deploy/docker/.env.docker"
fi

if ! grep -q '^APP_KEY=base64:' .env; then
    php artisan key:generate --force --ansi
fi

php artisan package:discover --ansi

mkdir -p database
touch database/database.sqlite

php artisan migrate --force
php artisan config:clear

mkdir -p storage/daemons/p2p storage/daemons/metrics storage/daemons/ai-chat
chown -R www-data:www-data database storage bootstrap/cache

# P2P_ALLOW_ORIGIN wajib diisi via compose (host:port Laravel container ini yang
# dipakai browser) — browser fetch p2pd LANGSUNG (bukan lewat Laravel), jadi CORS
# p2pd harus tahu origin persisnya. Default p2pd sendiri cuma cocok utk :5758.
: "${P2P_ALLOW_ORIGIN:?P2P_ALLOW_ORIGIN wajib diisi di compose, mis. http://localhost:15758,http://127.0.0.1:15758}"
export P2P_ALLOW_ORIGIN

echo "[entrypoint] siap — menyalakan supervisord (octane :5758 + queue + p2pd :3040)"
exec /usr/bin/supervisord -c /etc/supervisor/conf.d/supervisord.conf
