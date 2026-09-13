#!/usr/bin/env bash
# Entrypoint container desktop-lengkap (P2P testing). Reimplementasi bagian
# Laravel-setup dari bin/install.sh secara Linux-native, sama pola dengan
# docker/entrypoint.sh (uji-install) — beda: di sini juga siapkan dir daemon
# (identity p2pd persist di volume) & wajibkan P2P_ALLOW_ORIGIN terisi sebelum
# supervisord start p2pd (lihat supervisord.conf).
set -euo pipefail

# Image base biasanya TIDAK datang dengan /etc/machine-id terisi (beda dari host
# Linux asli yang selalu punya ini sejak install) — tanpa ini,
# `App\KeyVault\MachineId\LinuxMachineId::current()` gagal
# "Gagal membaca machine-id dari /etc/machine-id", bikin `key:generate`/root
# ceremony/unlock APAPUN gagal duluan sebelum sempat coba apa-apa.
#
# Nilainya disimpan di /app/storage (named volume), BUKAN cuma di /etc/machine-id:
# /etc ada di writable layer container, jadi recreate apa pun — termasuk
# `up --force-recreate` yang tak menyentuh volume — melahirkan nilai baru. Semua
# envelope KeyVault (root share, operational-signer, buyer) di-wrap machine-bound ke
# nilai ini; sesudah berganti, key-key itu tak bisa di-unlock lagi dan errornya
# berbunyi seperti passphrase salah padahal benar. DLABSOS_MACHINE_ID mengesampingkan
# keduanya, untuk mesin yang nilainya mau dipegang dari luar.
MACHINE_ID_STORE=/app/storage/machine-id
mkdir -p /app/storage

if [[ -n "${DLABSOS_MACHINE_ID:-}" ]]; then
    printf '%s\n' "$DLABSOS_MACHINE_ID" > "$MACHINE_ID_STORE"
elif [[ ! -s "$MACHINE_ID_STORE" ]]; then
    if [[ -s /etc/machine-id ]]; then
        # Container yang sudah hidup sebelum penyimpanan ini ada: pungut nilai yang
        # sedang dipakai alih-alih menerbitkan yang baru — menerbitkan yang baru di
        # sini persis membunuh key yang ingin kita selamatkan.
        cp /etc/machine-id "$MACHINE_ID_STORE"
    else
        (command -v dbus-uuidgen >/dev/null 2>&1 && dbus-uuidgen) > "$MACHINE_ID_STORE" \
            || openssl rand -hex 16 > "$MACHINE_ID_STORE"
    fi
fi

cp "$MACHINE_ID_STORE" /etc/machine-id
echo "[entrypoint] machine-id: $(cat /etc/machine-id) (dari $MACHINE_ID_STORE)"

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

# RootPolicy genesis: tanpanya `root_keys` kosong dan ingest event root-authored
# fail-closed — node sehat, tapi tak satu pun cert bisa diverifikasi sehingga tak
# satu pun lisensi bisa mendarat. Yang ditanam hanya PUBLIC key + threshold.
# Idempoten dan exit 0 saat tak ada genesis, jadi `set -e` di atas tak menjatuhkan
# instalasi yang memang belum punya root (lihat LicenseRootPolicySeedCommand).
php artisan license:root-policy:seed

mkdir -p storage/daemons/p2p storage/daemons/metrics storage/daemons/ai-chat
chown -R www-data:www-data database storage bootstrap/cache

# P2P_ALLOW_ORIGIN wajib diisi via compose (host:port Laravel container ini yang
# dipakai browser) — browser fetch p2pd LANGSUNG (bukan lewat Laravel), jadi CORS
# p2pd harus tahu origin persisnya. Default p2pd sendiri cuma cocok utk :5758.
: "${P2P_ALLOW_ORIGIN:?P2P_ALLOW_ORIGIN wajib diisi di compose, mis. http://localhost:15758,http://127.0.0.1:15758}"
export P2P_ALLOW_ORIGIN

echo "[entrypoint] siap — menyalakan supervisord (octane :5758 + queue + p2pd :3040)"
exec /usr/bin/supervisord -c /etc/supervisor/conf.d/supervisord.conf
