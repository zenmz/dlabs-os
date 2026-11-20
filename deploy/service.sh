#!/usr/bin/env bash
# launchctl wrapper for server.test (like systemctl {start,stop,restart,status} server-test).
set -euo pipefail

# server-test = octane:start --server=frankenphp (port 5758, see deploy/launchd/com.dlabs.server-test.plist).
# server-test-queue = queue:work (required for RebuildAssetsJob). server-test-reverb = reverb:start
# (WebSocket broadcast for realtime window layout sync across tabs).
#
# Manages ONLY the labels below; daemons are handled by `php artisan daemon:sync`, not here.
LABELS=("com.dlabs.server-test" "com.dlabs.server-test-queue" "com.dlabs.server-test-reverb")
APP_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

domain_for() { echo "gui/$(id -u)/$1"; }
plist_src_for() { echo "$APP_DIR/deploy/launchd/$1.plist"; }
plist_dst_for() { echo "$HOME/Library/LaunchAgents/$1.plist"; }

usage() {
    echo "usage: $0 {install|uninstall|start|stop|restart|status}"
    exit 1
}

is_loaded() {
    launchctl print "$(domain_for "$1")" &>/dev/null
}

case "${1:-}" in
    install)
        for label in "${LABELS[@]}"; do
            cp "$(plist_src_for "$label")" "$(plist_dst_for "$label")"
            launchctl bootstrap "gui/$(id -u)" "$(plist_dst_for "$label")"
        done
        echo "Installed. server.test is managed by launchd at http://server.test:5758 (+ queue worker for RebuildAssetsJob)"
        ;;
    uninstall)
        for label in "${LABELS[@]}"; do
            launchctl bootout "$(domain_for "$label")" 2>/dev/null || true
            rm -f "$(plist_dst_for "$label")"
        done
        echo "Removed from launchd."
        ;;
    start)
        # bootout (stop) fully unloads the job and kickstart only works on bootstrapped jobs, so re-bootstrap if not loaded.
        for label in "${LABELS[@]}"; do
            if is_loaded "$label"; then
                launchctl kickstart "$(domain_for "$label")"
            else
                launchctl bootstrap "gui/$(id -u)" "$(plist_dst_for "$label")"
            fi
        done
        ;;
    stop)
        for label in "${LABELS[@]}"; do
            launchctl bootout "$(domain_for "$label")"
        done
        ;;
    restart)
        for label in "${LABELS[@]}"; do
            if is_loaded "$label"; then
                launchctl kickstart -k "$(domain_for "$label")"
            else
                launchctl bootstrap "gui/$(id -u)" "$(plist_dst_for "$label")"
            fi
        done
        ;;
    status)
        for label in "${LABELS[@]}"; do
            echo "── $label ──"
            launchctl print "$(domain_for "$label")" || true
            echo
        done
        ;;
    *)
        usage
        ;;
esac
