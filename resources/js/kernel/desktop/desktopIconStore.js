// Pintasan app di area desktop. Disimpan server-side lewat Setting
// (key desktop_icons) tanpa cache localStorage — mengikuti dockStore, bukan
// backgroundStore: susunan ikon tak menyebabkan flash yang perlu ditambal, dan
// satu sumber kebenaran lebih murah daripada dua yang harus direkonsiliasi.
import { get, writable } from 'svelte/store';
import { warn } from '../lib/log.js';
import { arrangeAll, findFreeCell, firstFreeCell, gridMetrics } from '../lib/desktopIcons.js';

const ENDPOINT = '/api/desktop-icons';

// [{ slug, col, row }] — kolom dihitung dari tepi KANAN layar (lihat lib/desktopIcons.js).
export const desktopIcons = writable([]);

// Seleksi tidak ikut persist: ia keadaan sesi, bukan preferensi.
export const selectedIcons = writable(new Set());

export async function loadDesktopIcons() {
    try {
        const res = await fetch(ENDPOINT, { headers: { Accept: 'application/json' } });
        const data = await res.json();
        desktopIcons.set(Array.isArray(data.items) ? data.items : []);
    } catch (e) {
        warn('desktopIconStore', 'gagal memuat ikon desktop', e);
    }
}

export async function saveDesktopIcons(items) {
    desktopIcons.set(items);

    try {
        await fetch(ENDPOINT, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ items }),
        });
    } catch (e) {
        // Gagal simpan — susunan baru tetap kepakai di sesi ini.
        warn('desktopIconStore', 'gagal menyimpan ikon desktop', e);
    }
}

export function hasIcon(slug) {
    return get(desktopIcons).some((i) => i.slug === slug);
}

export function addIcon(slug, metrics) {
    const items = get(desktopIcons);
    if (items.some((i) => i.slug === slug)) return;

    saveDesktopIcons([...items, { slug, ...firstFreeCell(items, metrics) }]);
}

export function removeIcon(slug) {
    saveDesktopIcons(get(desktopIcons).filter((i) => i.slug !== slug));
    selectedIcons.update((set) => {
        const next = new Set(set);
        next.delete(slug);
        return next;
    });
}

export function arrangeIcons(metrics) {
    saveDesktopIcons(arrangeAll(get(desktopIcons), metrics));
}

// Sel yang sudah tak ada lagi setelah viewport mengecil akan menaruh ikon di
// luar layar — jepit saat metrics berubah. Menjepit saja bisa menumpuk beberapa
// ikon di baris/kolom terakhir yang sama, jadi yang terjepit dicarikan sel bebas
// terdekat. Hanya menulis kalau benar-benar ada yang bergeser, supaya resize
// biasa tak menembakkan PUT terus-menerus.
export function clampIconsToGrid(metrics) {
    const items = get(desktopIcons);
    const taken = new Set();
    let changed = false;

    const next = items.map((item) => {
        const spot = findFreeCell(item, taken, metrics);
        taken.add(`${spot.col}:${spot.row}`);
        if (spot.col !== item.col || spot.row !== item.row) changed = true;

        return { ...item, ...spot };
    });

    if (changed) saveDesktopIcons(next);
}

export { gridMetrics };
