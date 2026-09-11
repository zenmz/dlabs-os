#!/usr/bin/env bash
# Wrapper launchctl untuk mengelola server.test (setara systemctl {start,stop,restart,status} server-test).
set -euo pipefail

# server-test = octane:start --server=frankenphp (HTTP worker mode, port 5758 —
# lihat deploy/launchd/com.dlabs.server-test.plist). server-test-queue = queue:work
# (wajib untuk RebuildAssetsJob, app/Plugins/DSystem/Jobs/ — bukan lagi untuk AI chat,
# yang sejak migrasi ke daemon aichatd dipanggil sinkron langsung dari request handler,
# lihat AiChatService::sendMessage()). server-test-reverb = reverb:start (WebSocket
# broadcast, sinkronisasi realtime window layout antar tab/desktop — lihat
# windowStore.js & WindowLayoutUpdated).
#
# Script ini HANYA mengelola label app di atas. Daemon widget (metricsd/aichatd)
# punya lifecycle launchd sendiri yang dinamis per widget terpasang — dikelola
# `php artisan daemon:sync` (lihat App\Support\DaemonManager), bukan di sini.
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
        echo "Terpasang. server.test dikelola launchd di http://server.test:5758 (+ queue worker untuk RebuildAssetsJob)"
        ;;
    uninstall)
        for label in "${LABELS[@]}"; do
            launchctl bootout "$(domain_for "$label")" 2>/dev/null || true
            rm -f "$(plist_dst_for "$label")"
        done
        echo "Dilepas dari launchd."
        ;;
    start)
        # bootout (stop) melepas job dari domain launchd sepenuhnya — kickstart
        # hanya bekerja pada job yang masih ter-bootstrap, jadi start harus
        # bootstrap ulang kalau job belum/tidak lagi terdaftar.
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
