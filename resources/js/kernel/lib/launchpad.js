// Logika murni Launchpad ("Applications") — kategori, pencarian, navigasi grid.
//
// Sengaja dipisah dari `desktop/Launchpad.svelte`: repo ini tak punya harness
// test komponen Svelte (`npm run test:js` cuma `node --test` atas modul JS
// murni), jadi apa pun yang bisa salah secara diam-diam — kategori tak dikenal,
// peringkat hasil cari, index seleksi yang lompat ke baris tak ada — harus
// hidup di sini supaya ada yang menjaganya. Polanya meniru
// `plugins/dkit/catalog/index.js` (`filterCatalog`).

import { resolveDescription } from './packageText.js';

// Kategori yang dikenal. `key` = nilai field `category` di manifest.json plugin,
// `label` = teks tab. Urutan di sini = urutan tab tampil.
export const CATEGORIES = [
    { key: 'productivity', label: 'Produktivitas' },
    { key: 'development', label: 'Pengembangan' },
    { key: 'communication', label: 'Komunikasi' },
    { key: 'marketplace', label: 'Marketplace' },
    { key: 'system', label: 'Sistem' },
    { key: 'other', label: 'Lainnya' },
];

export const ALL_CATEGORY = { key: 'all', label: 'Semua' };

const KNOWN = new Set(CATEGORIES.map((c) => c.key));

/**
 * Kategori sebuah app. Manifest plugin pihak ketiga boleh tak punya `category`
 * (atau menulis nilai yang tak dikenal) — itu bukan error, cuma jatuh ke
 * 'other'. Jangan diperketat: plugin di-install dari .zip luar.
 */
export function categoryOf(app) {
    const key = typeof app?.category === 'string' ? app.category.trim().toLowerCase() : '';
    return KNOWN.has(key) ? key : 'other';
}

/**
 * Tab yang layak ditampilkan: 'Semua' + kategori yang benar-benar terisi.
 * Kalau seluruh app jatuh ke satu kategori, deret tab tak ada gunanya —
 * pemanggil boleh menyembunyikannya saat panjangnya <= 2.
 */
export function availableCategories(apps) {
    const filled = new Set((apps ?? []).map(categoryOf));
    return [ALL_CATEGORY, ...CATEGORIES.filter((c) => filled.has(c.key))];
}

// Peringkat kecocokan: makin kecil makin di atas. -1 = tidak cocok sama sekali.
function rank(app, q, activeLocale) {
    const name = String(app?.name ?? '').toLowerCase();
    const slug = String(app?.slug ?? '').toLowerCase();
    const desc = String(resolveDescription(app, slug, activeLocale) ?? '').toLowerCase();

    if (name.startsWith(q) || slug.startsWith(q)) return 0;
    if (name.includes(q) || slug.includes(q)) return 1;
    if (desc.includes(q)) return 2;
    return -1;
}

/**
 * Saring + urutkan daftar app.
 *
 * Query kosong: urutan masukan DIPERTAHANKAN apa adanya — pemanggil sudah
 * melewatkannya lewat `orderApps()` (dockStore.js) supaya urutan Launchpad
 * sama dengan dock. Jangan diurutkan ulang di sini.
 *
 * Query terisi: peringkat prefix-nama > substring-nama > deskripsi, lalu
 * **nama terpendek menang**. Tiebreak panjang itu yang membuat "mark"
 * menaruh *DMarket* di atas *DMarket Governance* — tanpa itu urutan dock yang
 * memutuskan, dan hasil teratas (yang dibuka Enter) jadi app yang paling tak
 * spesifik. Urutan masukan tinggal jadi tiebreak terakhir supaya sort tetap
 * deterministik untuk nama sama panjang.
 *
 * @param {string} [activeLocale]  locale aktif untuk resolusi `manifest.description`
 *   terlokalkan (lihat packageText.js); default 'en' kalau pemanggil tak menyertakan.
 */
export function filterApps(apps, query, categoryKey = 'all', activeLocale) {
    const list = apps ?? [];
    const inCategory =
        !categoryKey || categoryKey === 'all' ? list : list.filter((app) => categoryOf(app) === categoryKey);

    const q = String(query ?? '').trim().toLowerCase();
    if (!q) return inCategory.slice();

    return inCategory
        .map((app, i) => ({ app, i, r: rank(app, q, activeLocale), len: String(app?.name ?? '').length }))
        .filter((x) => x.r >= 0)
        .sort((a, b) => a.r - b.r || a.len - b.len || a.i - b.i)
        .map((x) => x.app);
}

/**
 * Index seleksi berikutnya untuk navigasi panah di grid `cols` kolom.
 *
 * Clamp di tepi, TIDAK wrap: wrap di grid dua dimensi bikin seleksi melompat
 * ke sisi berlawanan dan user kehilangan jejak. Baris terakhir yang tak penuh
 * ditangani lewat clamp `total - 1` — ArrowDown dari kolom 5 baris kedua ke
 * baris ketiga yang cuma berisi 2 item mendarat di item terakhir, bukan di
 * index yang tak ada.
 *
 * @returns {number} index baru, atau `index` kalau tombolnya bukan navigasi.
 */
export function moveSelection(index, key, cols, total) {
    if (total <= 0) return -1;
    const c = Math.max(1, cols | 0);
    // index -1 (belum ada seleksi) → tombol navigasi apa pun memilih item pertama.
    if (index < 0) return key === 'End' ? total - 1 : 0;

    const clamp = (i) => Math.min(total - 1, Math.max(0, i));

    switch (key) {
        case 'ArrowRight':
            return clamp(index + 1);
        case 'ArrowLeft':
            return clamp(index - 1);
        case 'ArrowDown':
            // Sudah di baris terakhir → jangan pindah (bukan clamp ke item
            // terakhir; itu bikin kursor geser ke samping tanpa diminta).
            return index + c > total - 1 ? index : index + c;
        case 'ArrowUp':
            return index - c < 0 ? index : index - c;
        case 'Home':
            return 0;
        case 'End':
            return total - 1;
        default:
            return index;
    }
}

/** Tombol yang ditangani `moveSelection` — pemanggil pakai ini untuk `preventDefault`. */
export function isGridNavKey(key) {
    return ['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp', 'Home', 'End'].includes(key);
}

/**
 * Apakah tombol navigasi ini milik KURSOR TEKS di kolom search, bukan milik grid?
 *
 * Fokus sengaja tetap tinggal di kolom search selagi panah menggeser sorotan di
 * grid, jadi dua konsumen berebut tombol yang sama. Aturan yang dipakai =
 * aturan tepi caret: selama caret masih punya teks untuk dijelajahi ke arah
 * itu, teks yang menang; begitu mentok di ujung, grid yang ambil alih.
 *
 * Versi pertama memakai aturan yang jauh lebih kasar ("ada query → semua ←/→
 * milik teks"), dan akibatnya ←/→ TIDAK PERNAH bisa menggeser sorotan begitu
 * user mengetik satu huruf — cacat yang baru ketahuan saat dijalankan, bukan
 * dari membaca kode.
 *
 * ↑/↓ tak pernah milik teks: kolomnya satu baris.
 *
 * @param {string} key
 * @param {{selectionStart:number|null, selectionEnd:number|null, length:number}|null} caret
 *        null = fokus bukan di kolom teks.
 */
export function caretOwnsKey(key, caret) {
    if (!caret) return false;
    const start = caret.selectionStart ?? 0;
    const end = caret.selectionEnd ?? start;
    // Ada teks tersorot → biarkan tombol apa pun mengurus seleksi teks itu dulu.
    if (start !== end) return key === 'ArrowLeft' || key === 'ArrowRight' || key === 'Home' || key === 'End';
    if (key === 'ArrowLeft' || key === 'Home') return start > 0;
    if (key === 'ArrowRight' || key === 'End') return end < caret.length;
    return false;
}
