#!/usr/bin/env bash
# install.sh — Setup script untuk Server Manager Dashboard
# Platform: macOS (Homebrew) + Linux (Homebrew/Linuxbrew untuk testing Docker)

set -euo pipefail

# ─── Colors ───────────────────────────────────────────────────────────────────
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
CYAN='\033[0;36m'
BOLD='\033[1m'
NC='\033[0m'

# ─── Helpers ──────────────────────────────────────────────────────────────────
info()    { echo -e "${BLUE}  →${NC} $1"; }
success() { echo -e "${GREEN}  ✓${NC} $1"; }
warn()    { echo -e "${YELLOW}  ⚠${NC} $1"; }
error()   { echo -e "${RED}  ✗${NC} $1"; exit 1; }
step()    { echo -e "\n${BOLD}${CYAN}━━━ $1 ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"; }

# ─── Platform Detection ───────────────────────────────────────────────────────
if [[ "$(uname -s)" == "Darwin" ]]; then
    BREW_PREFIX="/opt/homebrew"
    IS_MACOS=true
    SED_INPLACE=(-i '')
else
    BREW_PREFIX="/home/linuxbrew/.linuxbrew"
    IS_MACOS=false
    SED_INPLACE=(-i)
fi

BREW="$BREW_PREFIX/bin/brew"
APP_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CURRENT_USER="$(whoami)"

# ─── PHP Version Map ──────────────────────────────────────────────────────────
# Format: "version:port:formula"
PHP_VERSIONS=(
    "8.5:9000:php"
    "8.4:9084:php@8.4"
    "8.3:9083:php@8.3"
    "8.2:9082:php@8.2"
    "8.1:9081:php@8.1"
    "8.0:9080:php@8.0"
    "7.4:9074:php@7.4"
)

# ─── Idempotent brew install ──────────────────────────────────────────────────
brew_install() {
    local formula="$1"
    if "$BREW" list "$formula" &>/dev/null; then
        info "$formula sudah terinstall, skip."
    else
        info "Menginstall $formula..."
        "$BREW" install "$formula"
        success "$formula terinstall."
    fi
}

# ─── Wait for service ─────────────────────────────────────────────────────────
wait_for() {
    local label="$1"
    local check_cmd="$2"
    local max=30
    info "Menunggu $label siap..."
    for i in $(seq 1 $max); do
        if eval "$check_cmd" &>/dev/null; then
            success "$label siap."
            return 0
        fi
        sleep 1
    done
    warn "$label belum siap setelah ${max}s, lanjutkan saja."
}

# ─── Patch .env value ─────────────────────────────────────────────────────────
# Replaces the line "KEY=..." in the .env, or appends if missing.
# Escapes sed metacharacters in both key and value so values containing
# '|', '&', '/', '\', etc. don't break the substitution.
set_env() {
    local key="$1"
    local value="$2"
    local file="${APP_DIR}/.env"
    local escaped_key escaped_value
    escaped_key=$(printf '%s' "$key" | sed 's/[][\\/.^$*]/\\&/g')
    escaped_value=$(printf '%s' "$value" | sed 's/[\\&|]/\\&/g')
    if grep -q "^${key}=" "$file"; then
        sed "${SED_INPLACE[@]}" "s|^${escaped_key}=.*|${escaped_key}=${escaped_value}|" "$file"
    else
        printf '%s=%s\n' "$key" "$value" >> "$file"
    fi
}

# ──────────────────────────────────────────────────────────────────────────────
# STEP 1: PREFLIGHT
# ──────────────────────────────────────────────────────────────────────────────
step "STEP 1: Preflight"

if [[ ! -x "$BREW" ]]; then
    error "Homebrew tidak ditemukan di $BREW_PREFIX.\nInstall Homebrew terlebih dahulu:\n  /bin/bash -c \"\$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)\""
fi

echo -e "\n${BOLD}Platform${NC}    : $(uname -s) ($(uname -m))"
echo -e "${BOLD}Homebrew${NC}    : $BREW_PREFIX"
echo -e "${BOLD}App Dir${NC}     : $APP_DIR"
echo -e "${BOLD}User${NC}        : $CURRENT_USER"
echo -e "${BOLD}PHP Versions${NC}: $(IFS=, ; echo "${PHP_VERSIONS[*]}" | sed 's/:[^,]*//g' | tr ',' ' ')"
echo ""

success "Preflight OK."

# ──────────────────────────────────────────────────────────────────────────────
# STEP 2: INSTALL HOMEBREW PACKAGES
# ──────────────────────────────────────────────────────────────────────────────
step "STEP 2: Install Homebrew Packages"

info "Update Homebrew..."
"$BREW" update --quiet

# Core kernel-only: php (8.5, CLI utk artisan/octane) + node + composer + redis (cache/session/
# queue). Infra web-env (nginx/mariadb/postgresql/supervisor + multi-PHP-FPM) diprovision plugin
# DWebEnv, lihat plugins/DWebEnv/provision.sh (STEP 9.7).
for pkg in php node composer redis; do
    brew_install "$pkg"
done

# ──────────────────────────────────────────────────────────────────────────────
# STEP 3: CONFIGURE REDIS
# ──────────────────────────────────────────────────────────────────────────────
step "STEP 3: Configure Redis"

brew_install redis

if "$BREW" services list | awk '$1 == "redis" && $2 == "started" { found=1 } END { exit !found }'; then
    info "Redis sudah running."
else
    "$BREW" services start redis
fi

wait_for "Redis" "${BREW_PREFIX}/bin/redis-cli ping | grep -q PONG"
success "Redis siap di 127.0.0.1:6379."


# ──────────────────────────────────────────────────────────────────────────────
# CATATAN: prasyarat web-env (Nginx, MariaDB, PostgreSQL, Supervisor, multi-PHP-FPM)
# TIDAK lagi diprovision core installer — itu milik plugin DWebEnv, ada di
# plugins/DWebEnv/provision.sh, dijalankan di STEP 9.7 (setelah kernel siap).
# Daemon paket dibangun daemon:sync (STEP 9.6); yang menjalankannya drunnerd.
# ──────────────────────────────────────────────────────────────────────────────

# ──────────────────────────────────────────────────────────────────────────────
# STEP 9: SETUP LARAVEL APP
# ──────────────────────────────────────────────────────────────────────────────
step "STEP 9: Setup Laravel App"

cd "$APP_DIR"

# Composer install
info "Menjalankan composer install..."
"$BREW_PREFIX/bin/composer" install \
    --no-interaction \
    --prefer-dist \
    --optimize-autoloader

# Install Octane (FrankenPHP) — worker serving di port 5758
info "Menginstall Octane (FrankenPHP)..."
"$BREW_PREFIX/bin/php" artisan octane:install --server=frankenphp --no-interaction

# Setup .env
if [[ ! -f .env ]]; then
    cp .env.example .env
    info ".env dibuat dari .env.example"
else
    info ".env sudah ada."
fi

# Patch .env values (core saja). Key PROJECT_MYSQL_*/PGSQL_* = koneksi ke DB proyek yang
# dikelola DWebEnv → diset oleh plugins/DWebEnv/provision.sh (butuh socket MariaDB, dll).
set_env "APP_NAME" '"Server Manager"'
set_env "APP_URL" "http://server.test:5758"
set_env "DB_CONNECTION" "sqlite"
set_env "REDIS_CLIENT" "predis"
set_env "REDIS_HOST" "127.0.0.1"
set_env "REDIS_PORT" "6379"
set_env "REDIS_PASSWORD" "null"
set_env "REDIS_PREFIX" ""
set_env "CACHE_STORE" "redis"
set_env "SESSION_DRIVER" "redis"
set_env "QUEUE_CONNECTION" "redis"

success ".env dikonfigurasi."

# Generate app key jika belum ada
APP_KEY_VAL=$(grep "^APP_KEY=" .env | cut -d= -f2-)
if [[ -z "$APP_KEY_VAL" ]]; then
    "$BREW_PREFIX/bin/php" artisan key:generate --ansi
    success "App key di-generate."
else
    info "App key sudah ada."
fi

# SQLite database
mkdir -p database
if [[ ! -f database/database.sqlite ]]; then
    touch database/database.sqlite
    success "SQLite database file dibuat."
fi

# Migrate
info "Menjalankan migrations..."
"$BREW_PREFIX/bin/php" artisan migrate --force
success "Migrations selesai."

# NPM
info "Menjalankan npm install..."
npm install --silent

info "Build assets..."
npm run build
success "Assets di-build."

# ──────────────────────────────────────────────────────────────────────────────
# STEP 9.5: SERVE SERVER.TEST VIA LAUNCHD (bukan nginx)
# ──────────────────────────────────────────────────────────────────────────────
step "STEP 9.5: Serve server.test via launchd"

if [[ "$IS_MACOS" == true ]]; then
    chmod +x "${APP_DIR}/deploy/service.sh"
    "${APP_DIR}/deploy/service.sh" uninstall &>/dev/null || true
    "${APP_DIR}/deploy/service.sh" install
    success "server.test dikelola launchd (octane:start frankenphp + queue worker RebuildAssetsJob) di http://server.test:5758"
    info "Kelola dengan: deploy/service.sh {start|stop|restart|status}"
else
    warn "Bukan macOS — launchd tidak tersedia. Jalankan manual: php artisan serve --host=127.0.0.1 --port=5758"
fi

# ──────────────────────────────────────────────────────────────────────────────
# STEP 9.6: BUILD ARTEFAK DAEMON PAKET
# ──────────────────────────────────────────────────────────────────────────────
step "STEP 9.6: Daemon paket"

# Secret aichatd (bukan tanggung jawab daemon:sync — .env dimuat daemon saat runtime).
AICHATD_ENV="${APP_DIR}/daemons/ai-chat/.env"
if [[ -d "${APP_DIR}/daemons/ai-chat" && ! -f "$AICHATD_ENV" && -f "${APP_DIR}/daemons/ai-chat/.env.example" ]]; then
    cp "${APP_DIR}/daemons/ai-chat/.env.example" "$AICHATD_ENV"
    warn "daemons/ai-chat/.env dibuat dari template — ISI CLAUDE_CODE_OAUTH_TOKEN SECARA MANUAL:"
    warn "  1. Jalankan: claude setup-token"
    warn "  2. Tempel token hasilnya ke ${AICHATD_ENV}"
fi

# Build artefak daemon (go build / venv+pip), lalu suruh runner muat ulang. Idempoten. Butuh
# toolchain (go, python3) — kalau tak ada, daemon:sync melaporkan error per-daemon tanpa
# menggagalkan install.
#
# CATATAN: skrip ini belum memasang drunnerd itu sendiri. Di mesin tanpa runner, daemon:sync
# menulis plist per-daemon dan launchd yang menjalankannya — jalur itu memang masih didukung,
# tapi berarti instalasi baru tidak mendapat pemindaian manifest otomatis.
if [[ "$IS_MACOS" == true ]]; then
    info "Sinkronkan daemon paket (php artisan daemon:sync)..."
    "$BREW_PREFIX/bin/php" artisan daemon:sync || warn "daemon:sync melaporkan masalah — cek toolchain (go/python3) lalu ulangi: php artisan daemon:sync"
    # Instalasi yang sudah menjalankan drunnerd: daemon dijalankan runner, dan
    # label launchd per-daemon TIDAK ada lagi. Menyebutnya di sini mengirim
    # orang ke `launchctl print` yang selalu menjawab "could not find service".
    success "Daemon paket disinkronkan (lihat: storage/daemons/drunner/drunnerd status, atau launchctl print gui/\$(id -u)/com.dlabs.server-test.daemon.<slug> di instalasi tanpa drunnerd)."
else
    warn "Bukan macOS — launchd tidak tersedia; daemon paket dilewati."
fi

# ──────────────────────────────────────────────────────────────────────────────
# STEP 9.7: PROVISIONING PRASYARAT PLUGIN (nginx/db/supervisor milik DWebEnv, dll)
# ──────────────────────────────────────────────────────────────────────────────
step "STEP 9.7: Provisioning plugin"

# Tiap plugin yang butuh prasyarat OS menaruh provision.sh di foldernya. Core installer cukup
# mendeteksi & menjalankannya LANGSUNG (bash, interaktif) — sudo bisa prompt password di sini.
# (Runtime/plugin:install pakai `php artisan provision:sync` yang non-interaktif.)
shopt -s nullglob
PROVISION_SCRIPTS=("${APP_DIR}"/plugins/*/provision.sh)
shopt -u nullglob

if [[ ${#PROVISION_SCRIPTS[@]} -eq 0 ]]; then
    info "Tidak ada plugin yang butuh provisioning."
else
    for prov in "${PROVISION_SCRIPTS[@]}"; do
        plugin_name="$(basename "$(dirname "$prov")")"
        info "Provisioning plugin ${plugin_name}: ${prov}"
        APP_DIR="$APP_DIR" bash "$prov" || warn "Provisioning ${plugin_name} melaporkan masalah — cek output di atas, ulangi manual: bash ${prov}"
    done
    success "Provisioning plugin selesai."
fi

# ──────────────────────────────────────────────────────────────────────────────
# STEP 10: /etc/hosts ENTRY
# ──────────────────────────────────────────────────────────────────────────────
step "STEP 10: /etc/hosts"

if awk '$1 !~ /^#/ && $2 == "server.test" { found=1 } END { exit !found }' /etc/hosts; then
    info "server.test sudah ada di /etc/hosts."
else
    echo "127.0.0.1 server.test" | sudo tee -a /etc/hosts > /dev/null
    success "127.0.0.1 server.test ditambahkan ke /etc/hosts."
fi

# ──────────────────────────────────────────────────────────────────────────────
# STEP 11: SUMMARY
# ──────────────────────────────────────────────────────────────────────────────
step "STEP 11: Summary"

echo ""
echo -e "${BOLD}Services Status:${NC}"
"$BREW" services list | grep -E "nginx|mariadb|postgresql|supervisor|^php|redis" || true

echo ""
echo -e "${BOLD}Redis:${NC}"
REDIS_PING=$("${BREW_PREFIX}/bin/redis-cli" ping 2>/dev/null || echo "FAIL")
printf "  redis-cli ping: %s\n" "$REDIS_PING"

echo ""
echo -e "${BOLD}PHP-FPM Ports:${NC}"
for entry in "${PHP_VERSIONS[@]}"; do
    IFS=: read -r ver port formula <<< "$entry"
    if "$BREW" list "$formula" &>/dev/null; then
        STATUS="$("$BREW" services list | grep "^${formula}" | awk '{print $2}' || echo unknown)"
        printf "  PHP %-4s  port %-6s  %s\n" "$ver" "$port" "$STATUS"
    fi
done

echo ""
echo -e "${BOLD}Akses Aplikasi:${NC}"
echo -e "  ${GREEN}http://server.test:5758${NC}   (via launchd, deploy/service.sh status untuk cek)"
echo ""
echo -e "${BOLD}Next Steps:${NC}"
echo -e "  cd ${APP_DIR}"
echo -e "  composer run dev          # jalankan dev server (artisan serve + queue + vite)"
echo ""
echo -e "${GREEN}${BOLD}Instalasi selesai!${NC}"
