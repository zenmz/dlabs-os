#!/usr/bin/env bash
# install.sh — setup script for the Server Manager Dashboard
# Platform: macOS (Homebrew) + Linux (Homebrew/Linuxbrew for Docker testing)

set -euo pipefail

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
CYAN='\033[0;36m'
BOLD='\033[1m'
NC='\033[0m'

info()    { echo -e "${BLUE}  →${NC} $1"; }
success() { echo -e "${GREEN}  ✓${NC} $1"; }
warn()    { echo -e "${YELLOW}  ⚠${NC} $1"; }
error()   { echo -e "${RED}  ✗${NC} $1"; exit 1; }
step()    { echo -e "\n${BOLD}${CYAN}━━━ $1 ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"; }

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

PHP_VERSIONS=(
    "8.5:9000:php"
    "8.4:9084:php@8.4"
    "8.3:9083:php@8.3"
    "8.2:9082:php@8.2"
    "8.1:9081:php@8.1"
    "8.0:9080:php@8.0"
    "7.4:9074:php@7.4"
)

brew_install() {
    local formula="$1"
    if "$BREW" list "$formula" &>/dev/null; then
        info "$formula already installed, skipping."
    else
        info "Installing $formula..."
        "$BREW" install "$formula"
        success "$formula installed."
    fi
}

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

step "STEP 1: Preflight"

if [[ ! -x "$BREW" ]]; then
    error "Homebrew not found at $BREW_PREFIX.\nInstall Homebrew first:\n  /bin/bash -c \"\$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)\""
fi

echo -e "\n${BOLD}Platform${NC}    : $(uname -s) ($(uname -m))"
echo -e "${BOLD}Homebrew${NC}    : $BREW_PREFIX"
echo -e "${BOLD}App Dir${NC}     : $APP_DIR"
echo -e "${BOLD}User${NC}        : $CURRENT_USER"
echo -e "${BOLD}PHP Versions${NC}: $(IFS=, ; echo "${PHP_VERSIONS[*]}" | sed 's/:[^,]*//g' | tr ',' ' ')"
echo ""

success "Preflight OK."

step "STEP 2: Install Homebrew Packages"

info "Updating Homebrew..."
"$BREW" update --quiet

# Core is kernel-only; web-env infra (nginx/mariadb/postgresql/supervisor/multi-PHP-FPM) is provisioned by the DWebEnv plugin (plugins/DWebEnv/provision.sh).
for pkg in php node composer; do
    brew_install "$pkg"
done


step "STEP 9: Setup Laravel App"

cd "$APP_DIR"

info "Running composer install..."
"$BREW_PREFIX/bin/composer" install \
    --no-interaction \
    --prefer-dist \
    --optimize-autoloader

info "Installing Octane (FrankenPHP)..."
"$BREW_PREFIX/bin/php" artisan octane:install --server=frankenphp --no-interaction

if [[ ! -f .env ]]; then
    cp .env.example .env
    info ".env created from .env.example"
else
    info ".env already exists."
fi

# PROJECT_MYSQL_*/PGSQL_* keys are set by plugins/DWebEnv/provision.sh.
set_env "APP_NAME" '"Server Manager"'
set_env "APP_URL" "http://server.test:5758"
set_env "DB_CONNECTION" "sqlite"

success ".env configured."

APP_KEY_VAL=$(grep "^APP_KEY=" .env | cut -d= -f2-)
if [[ -z "$APP_KEY_VAL" ]]; then
    "$BREW_PREFIX/bin/php" artisan key:generate --ansi
    success "App key generated."
else
    info "App key already set."
fi

mkdir -p database
if [[ ! -f database/database.sqlite ]]; then
    touch database/database.sqlite
    success "SQLite database file created."
fi

info "Running migrations..."
"$BREW_PREFIX/bin/php" artisan migrate --force
success "Migrations done."

info "Running npm install..."
npm install --silent

info "Building assets..."
npm run build
success "Assets built."

step "STEP 9.5: Serve server.test via launchd"

if [[ "$IS_MACOS" == true ]]; then
    chmod +x "${APP_DIR}/deploy/service.sh"
    "${APP_DIR}/deploy/service.sh" uninstall &>/dev/null || true
    "${APP_DIR}/deploy/service.sh" install
    success "server.test managed by launchd (octane:start frankenphp + queue worker RebuildAssetsJob) di http://server.test:5758"
    info "Manage with: deploy/service.sh {start|stop|restart|status}"
else
    warn "Not macOS — launchd unavailable. Run manually: php artisan serve --host=127.0.0.1 --port=5758"
fi

step "STEP 9.6: Daemon paket"

# aichatd secret; daemon:sync does not handle it (the daemon loads .env at runtime).
AICHATD_ENV="${APP_DIR}/daemons/ai-chat/.env"
if [[ -d "${APP_DIR}/daemons/ai-chat" && ! -f "$AICHATD_ENV" && -f "${APP_DIR}/daemons/ai-chat/.env.example" ]]; then
    cp "${APP_DIR}/daemons/ai-chat/.env.example" "$AICHATD_ENV"
    warn "daemons/ai-chat/.env created from template — SET CLAUDE_CODE_OAUTH_TOKEN MANUALLY:"
    warn "  1. Run: claude setup-token"
    warn "  2. Paste the resulting token into ${AICHATD_ENV}"
fi

# Needs go/python3; without them daemon:sync reports per-daemon errors without failing the install.
# drunnerd itself is not installed here: without a runner, daemon:sync writes per-daemon launchd plists.
if [[ "$IS_MACOS" == true ]]; then
    info "Syncing package daemons (php artisan daemon:sync)..."
    "$BREW_PREFIX/bin/php" artisan daemon:sync || warn "daemon:sync reported problems — check the toolchain (go/python3) and retry: php artisan daemon:sync"
    # Under drunnerd there are no per-daemon launchd labels, so the message below names both ways to check.
    success "Package daemons synced (see: storage/daemons/drunner/drunnerd status, or launchctl print gui/\$(id -u)/com.dlabs.server-test.daemon.<slug> on installs without drunnerd)."
else
    warn "Not macOS — launchd unavailable; package daemons skipped."
fi

step "STEP 9.7: Provisioning plugin"

# Run each plugin's provision.sh directly and interactively (sudo may prompt); plugin:install uses the non-interactive `php artisan provision:sync`.
shopt -s nullglob
PROVISION_SCRIPTS=("${APP_DIR}"/plugins/*/provision.sh)
shopt -u nullglob

if [[ ${#PROVISION_SCRIPTS[@]} -eq 0 ]]; then
    info "No plugin needs provisioning."
else
    for prov in "${PROVISION_SCRIPTS[@]}"; do
        plugin_name="$(basename "$(dirname "$prov")")"
        info "Provisioning plugin ${plugin_name}: ${prov}"
        APP_DIR="$APP_DIR" bash "$prov" || warn "Provisioning ${plugin_name} reported problems — check the output above, retry manually: bash ${prov}"
    done
    success "Plugin provisioning done."
fi

step "STEP 10: /etc/hosts"

if awk '$1 !~ /^#/ && $2 == "server.test" { found=1 } END { exit !found }' /etc/hosts; then
    info "server.test already in /etc/hosts."
else
    echo "127.0.0.1 server.test" | sudo tee -a /etc/hosts > /dev/null
    success "127.0.0.1 server.test added to /etc/hosts."
fi

step "STEP 11: Summary"

echo ""
echo -e "${BOLD}Services Status:${NC}"
"$BREW" services list | grep -E "nginx|mariadb|postgresql|supervisor|^php" || true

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
echo -e "${BOLD}App URL:${NC}"
echo -e "  ${GREEN}http://server.test:5758${NC}   (via launchd, check with deploy/service.sh status)"
echo ""
echo -e "${BOLD}Next Steps:${NC}"
echo -e "  cd ${APP_DIR}"
echo -e "  composer run dev          # start the dev server (artisan serve + queue + vite)"
echo ""
echo -e "${GREEN}${BOLD}Installation complete!${NC}"
