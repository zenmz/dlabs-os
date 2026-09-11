// Penempatan rail dock: berapa besar ikon, berapa kolom, dan kapan menyerah ke
// scroll — plus comparator sisip untuk drag-reorder. Tinggal di kernel/lib/
// (bukan di dalam Desktop.svelte) karena salahnya "kelihatan wajar": ikon yang
// sedikit terlalu kecil atau item yang mendarat satu slot meleset tak menimbulkan
// error apa pun, jadi ia butuh harness.

export const DOCK_ICON_MAX = 48; // 3rem
export const DOCK_ICON_MIN = 32; // 2rem
export const DOCK_GAP_MAX = 13.6; // 0.85rem
export const DOCK_GAP_MIN = 6; // 0.375rem
export const DOCK_MAX_COLS = 2;

// Tinggi total rail untuk satu kandidat ukuran. `appCount` dibagi ke `cols`
// kolom; baris Launchpad & baris DSystem SELALU satu baris penuh (span semua
// kolom), jadi keduanya dihitung sebagai baris tersendiri, bukan ikut dibagi.
function railHeight({ appCount, hasSystem, cols, icon, gap }) {
    const appRows = Math.ceil(appCount / cols);
    const rows = 1 + appRows + (hasSystem ? 1 : 0);
    // Tiap divider menambah satu baris tipis + satu gap ekstra: satu di bawah
    // Launchpad, satu di atas DSystem.
    const dividers = 1 + (hasSystem ? 1 : 0);
    const gaps = Math.max(0, rows + dividers - 1);

    return rows * icon + dividers + gaps * gap;
}

// Interpolasi linear icon+gap antara max↔min supaya pas dengan ruang tersedia.
// Null kalau ukuran minimum pun masih kelebihan.
function fitAtCols({ appCount, hasSystem, cols, available }) {
    const dims = { appCount, hasSystem, cols };
    const maxHeight = railHeight({ ...dims, icon: DOCK_ICON_MAX, gap: DOCK_GAP_MAX });
    if (maxHeight <= available) return { icon: DOCK_ICON_MAX, gap: DOCK_GAP_MAX, cols, scroll: false };

    const minHeight = railHeight({ ...dims, icon: DOCK_ICON_MIN, gap: DOCK_GAP_MIN });
    if (minHeight > available) return null;

    const t = (available - minHeight) / (maxHeight - minHeight);

    return {
        icon: Math.round(DOCK_ICON_MIN + t * (DOCK_ICON_MAX - DOCK_ICON_MIN)),
        gap: Math.round(DOCK_GAP_MIN + t * (DOCK_GAP_MAX - DOCK_GAP_MIN)),
        cols,
        scroll: false,
    };
}

// Urutan degradasi: mengecil dulu di satu kolom, baru pecah ke dua kolom, baru
// scroll. Kolom kedua ditawarkan SESUDAH penyusutan karena rail yang melebar
// memakan area desktop yang dipakai window & ikon — menyusut lebih murah.
export function computeDockLayout({ appCount, hasSystem, available }) {
    if (appCount <= 0) {
        return { icon: DOCK_ICON_MAX, gap: DOCK_GAP_MAX, cols: 1, scroll: false };
    }

    for (let cols = 1; cols <= DOCK_MAX_COLS; cols++) {
        const fit = fitAtCols({ appCount, hasSystem, cols, available });
        if (fit) return fit;
    }

    return { icon: DOCK_ICON_MIN, gap: DOCK_GAP_MIN, cols: DOCK_MAX_COLS, scroll: true };
}

// Index sisip untuk item yang sedang diseret, dalam URUTAN BACA (baris dulu,
// baru kolom di dalam baris). Versi lama cuma membandingkan midpoint Y — benar
// selama rail satu kolom, langsung salah begitu ada kolom kedua karena dua item
// bertetangga horizontal punya Y yang sama.
//
// `rects` = kotak item LAIN (yang diseret sudah dikecualikan pemanggil), dalam
// urutan render. Toleransi baris = setengah tinggi kotak: dua item dianggap
// sebaris kalau pusatnya lebih dekat dari itu secara vertikal.
export function insertionIndex(rects, pointer) {
    for (let i = 0; i < rects.length; i++) {
        const rect = rects[i];
        const cx = rect.left + rect.width / 2;
        const cy = rect.top + rect.height / 2;
        const sameRow = Math.abs(cy - pointer.y) < rect.height / 2;

        if (sameRow ? cx > pointer.x : cy > pointer.y) return i;
    }

    return rects.length;
}
