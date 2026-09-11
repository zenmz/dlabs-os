// Lebar sidebar primitive <Sidebar> (@dlabsos/ui), disimpan server-side lewat
// Setting (key sidebar_widths) alih-alih localStorage — konsisten dengan store
// kernel lain (widget_layout, window_layout) dan bisa dibaca/ditulis dari luar
// browser. Bentuk data: { [key]: px }, key = slug plugin pemakai.
//
// Sengaja ditaruh di kernel/lib/ (bukan kernel/desktop/) supaya @dlabsos/ui
// tidak bergantung pada lapisan desktop, dan supaya cache di bawah ini tetap
// SATU instance dibagi semua island (kebijakan modul singleton repo ini) —
// kalau tidak, tiap plugin akan menembak GET-nya sendiri dan PUT terakhir
// menimpa lebar plugin lain.

import { warn } from './log.js';

const ENDPOINT = '/api/sidebar-widths';
const SAVE_DEBOUNCE_MS = 400;

let widths = {};
let loadPromise = null;
let loaded = false;
let saveTimer = null;

// Satu GET untuk seluruh desktop: pemanggil ke-2 dst. menunggu promise yang sama.
export function loadSidebarWidths() {
    if (!loadPromise) {
        loadPromise = (async () => {
            try {
                const res = await fetch(ENDPOINT, { headers: { Accept: 'application/json' } });
                const data = await res.json();
                if (data && typeof data.widths === 'object' && data.widths !== null) {
                    widths = data.widths;
                }
            } catch (e) {
                // Gagal fetch (mis. offline) — sidebar tampil di lebar default,
                // cuma lebar tersimpan belum ter-restore. Tidak fatal.
                warn('sidebarWidth', 'gagal memuat lebar sidebar', e);
            }
            loaded = true;
        })();
    }

    return loadPromise;
}

export function getSidebarWidth(key) {
    const value = widths[key];

    return Number.isFinite(value) ? value : null;
}

// Dipanggil di titik commit (pointerup / reset), bukan tiap pointermove.
// Debounce tetap ada sebagai jaring pengaman kalau ada beberapa sidebar
// (window berbeda) di-drag beruntun — PUT selalu mengirim objek penuh, jadi
// tembakan terakhir sudah memuat semua perubahan sebelumnya.
export function saveSidebarWidth(key, px) {
    if (!key) return;

    widths = { ...widths, [key]: px };

    // Guard: jangan menulis sebelum GET pertama selesai, kalau tidak nilai
    // default menimpa lebar tersimpan milik plugin lain yang belum sempat masuk
    // cache.
    if (!loaded) return;

    clearTimeout(saveTimer);
    saveTimer = setTimeout(flush, SAVE_DEBOUNCE_MS);
}

// Melupakan override sebuah key (double-click handle = balik ke lebar default).
export function resetSidebarWidth(key) {
    if (!key || !(key in widths)) return;

    const next = { ...widths };
    delete next[key];
    widths = next;

    if (!loaded) return;

    clearTimeout(saveTimer);
    saveTimer = setTimeout(flush, SAVE_DEBOUNCE_MS);
}

async function flush() {
    try {
        await fetch(ENDPOINT, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ widths }),
        });
    } catch (e) {
        // Gagal simpan — lebar baru tetap kepakai di sesi ini.
        warn('sidebarWidth', 'gagal menyimpan lebar sidebar', e);
    }
}
