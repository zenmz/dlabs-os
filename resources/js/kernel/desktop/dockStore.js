import { writable } from 'svelte/store';
import { warn } from '../lib/log.js';

// Keadaan dock disimpan server-side lewat Setting (key dock_order & dock_hidden),
// bukan localStorage — supaya konsisten kalau workspace diakses dari browser lain.
// Store ini cuma cache in-memory dari nilai itu; loadDock() mengisinya saat
// Desktop.svelte mount, save*() menulis balik ke server.
export const dockOrder = writable([]);

// Slug yang DICABUT user dari rail. Opt-out, bukan whitelist: plugin yang baru
// di-install harus muncul sendiri di dock tanpa langkah tambahan.
export const dockHidden = writable([]);

const ENDPOINT = '/api/dock-order';

export async function loadDock() {
    try {
        const res = await fetch(ENDPOINT);
        const data = await res.json();
        dockOrder.set(data.order ?? []);
        dockHidden.set(data.hidden ?? []);
    } catch (e) {
        // Gagal fetch (mis. offline) — dock tetap tampil pakai urutan default
        // (urutan asli dari /api/plugins), cuma reorder belum ter-restore.
        warn('dockStore', 'gagal memuat keadaan dock', e);
    }
}

export async function saveDockOrder(order) {
    dockOrder.set(order);
    await put({ order }, 'gagal menyimpan urutan dock');
}

export async function saveDockHidden(hidden) {
    dockHidden.set(hidden);
    await put({ hidden }, 'gagal menyimpan daftar dock tersembunyi');
}

// PUT mengirim HANYA field yang berubah — controller menulis per-field, jadi
// reorder tak ikut mengosongkan daftar tersembunyi (dan sebaliknya).
async function put(payload, message) {
    try {
        await fetch(ENDPOINT, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify(payload),
        });
    } catch (e) {
        // Gagal simpan — nilai baru tetap kepakai di sesi ini, cuma tidak
        // ter-persist ke server. Tidak fatal buat UX.
        warn('dockStore', message, e);
    }
}

// Urutkan `apps` (dari /api/plugins) sesuai `order` (array slug tersimpan).
// App yang belum ada di `order` (plugin baru/belum pernah di-reorder) ditaruh
// di akhir sesuai urutan asli. Slug di `order` yang app-nya sudah tidak ada
// (plugin di-uninstall) otomatis hilang karena cuma app yang ada yang di-map.
// Slug duplikat di `order` (seharusnya tidak mungkin lewat endpoint yang sudah
// validasi `distinct`, tapi dijaga di sini juga — kalau tidak, {#each ... (app.slug)}
// di Desktop.svelte bisa dapat key ganda) di-dedup, kemunculan pertama menang.
export function orderApps(apps, order) {
    const bySlug = new Map(apps.map((app) => [app.slug, app]));
    const knownSlugs = new Set();
    const known = [];
    for (const slug of order) {
        if (knownSlugs.has(slug)) continue;
        const app = bySlug.get(slug);
        if (!app) continue;
        knownSlugs.add(slug);
        known.push(app);
    }
    const rest = apps.filter((app) => !knownSlugs.has(app.slug));
    return [...known, ...rest];
}
