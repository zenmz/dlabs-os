import { derived, writable } from 'svelte/store';
import { swallow } from '../lib/log.js';

const STORAGE_KEY = 'workspace.theme.v1';
const API_URL = '/api/desktop-preferences/theme';
const media = window.matchMedia('(prefers-color-scheme: dark)');

function loadPersisted() {
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        return raw === 'light' || raw === 'dark' || raw === 'auto' ? raw : 'auto';
    } catch {
        return 'auto';
    }
}

// Preferensi user: 'light' | 'dark' | 'auto'. Cache localStorage dipakai sbg nilai
// awal instan (hindari flash tema saat load); backend (Setting `desktop_theme`)
// tetap sumber kebenaran final, termasuk saat diubah asisten AI lewat tool MCP
// desktop.set_theme (yang tak bisa menjangkau localStorage browser).
export const theme = writable(loadPersisted());

theme.subscribe((value) => {
    try {
        localStorage.setItem(STORAGE_KEY, value);
    } catch {
        // localStorage tidak tersedia (private mode dsb) — theme cukup tidak ter-persist.
    }
});

fetch(API_URL)
    .then((r) => r.json())
    .then((data) => {
        if (data.theme === 'light' || data.theme === 'dark' || data.theme === 'auto') {
            theme.set(data.theme);
        }
    })
    .catch(swallow('themeStore', 'gagal memuat preferensi tema — pakai cache localStorage'));

const systemPrefersDark = writable(media.matches);
media.addEventListener('change', (event) => systemPrefersDark.set(event.matches));

// Nilai aktual yang benar-benar dipakai buat styling ('light'/'dark') — 'auto'
// di-resolve mengikuti preferensi OS lewat prefers-color-scheme, reaktif kalau
// preferensi sistem berubah saat aplikasi masih terbuka.
export const resolvedTheme = derived(
    [theme, systemPrefersDark],
    ([$theme, $systemPrefersDark]) => ($theme === 'auto' ? ($systemPrefersDark ? 'dark' : 'light') : $theme),
);

// Semua styling dark/light desktop+plugin digerakkan dari satu atribut ini
// (lihat body.desktop-body[data-theme] di resources/css/app.css) —
// plugin yang di-mount di dalam window otomatis mewarisi CSS var yang sama
// karena tetap berada di dalam <body> yang sama (lihat docs/00-reference/50-workspace/00-desktop-kernel.md).
//
// Transisi tema HALUS se-OS: saat pergantian nyata (bukan render awal), pasang
// kelas `theme-transition` sebentar lalu lepas ~450ms kemudian (lihat app.css) —
// jadi hanya MOMEN pergantian yang beranimasi, tak ada biaya transisi permanen
// di tiap interaksi. Dilewati bila user minta kurangi gerak.
let themeAnimTimer;
let firstThemeApply = true;
const prefersReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');

resolvedTheme.subscribe((value) => {
    const changed = document.body.dataset.theme !== value;
    document.body.dataset.theme = value;

    if (firstThemeApply || !changed) {
        firstThemeApply = false;
        return;
    }
    if (prefersReducedMotion.matches) return;

    document.body.classList.add('theme-transition');
    clearTimeout(themeAnimTimer);
    themeAnimTimer = setTimeout(() => document.body.classList.remove('theme-transition'), 450);
});

export function setTheme(value) {
    theme.set(value);
    fetch(API_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ theme: value }),
    }).catch(swallow('themeStore', 'gagal menyimpan tema — tetap kepakai di sesi ini'));
}
