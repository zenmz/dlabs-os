import { get, writable } from 'svelte/store';
import { warn } from '../lib/log.js';

// Layout grid widget (rail + overlay) disimpan server-side lewat Setting (key
// widget_layout), bukan localStorage — supaya konsisten kalau workspace diakses
// dari browser lain, dan supaya bisa dibaca/ditulis lewat MCP tool (server tak
// bisa baca localStorage browser). Store ini cuma cache in-memory dari nilai
// itu; loadWidgetLayout() mengisinya saat WidgetHost mount, saveWidgetLayout()
// menulis balik ke server. Grid virtual 24 kolom x 14 baris membentang seluruh
// desktop (lihat WidgetHost.svelte).
//
// Entry per key: { col, row, colSpan, rowSpan } — colSpan/rowSpan HANYA berbeda
// dari default manifest kalau widget itu pernah di-resize (lihat minSpanFor).
// Semua widget render fluid (100%/100% dari .grid-slot) sehingga ukuran render
// selalu == colSpan/rowSpan tersimpan — ini yang membuat findFreeSlot() akurat.
export const GRID_COLS = 24;
export const GRID_ROWS = 14;

export const widgetLayout = writable({});

export async function loadWidgetLayout() {
    try {
        const res = await fetch('/api/widget-layout');
        const data = await res.json();
        widgetLayout.set(data.layout ?? {});
    } catch (e) {
        // Gagal fetch (mis. offline) — widget tetap tampil di posisi default
        // (layoutFor jatuh ke fallback), cuma posisi tersimpan belum ter-restore.
        warn('widgetLayoutStore', 'gagal memuat layout widget', e);
    }
}

// Merge partial patch ({col,row} dari drag, atau {col,row,colSpan,rowSpan} dari
// resize) ke entry existing lalu PUT satu objek lengkap — satu fungsi dipakai
// baik commit drag maupun commit resize.
export async function saveWidgetLayout(key, patch) {
    const current = get(widgetLayout);
    const next = { ...current, [key]: { ...current[key], ...patch } };
    widgetLayout.set(next);
    try {
        await fetch('/api/widget-layout', {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ layout: next }),
        });
    } catch (e) {
        // Gagal simpan — layout baru tetap kepakai di sesi ini, cuma tidak
        // ter-persist ke server. Tidak fatal buat UX drag/resize.
        warn('widgetLayoutStore', 'gagal menyimpan layout widget', e);
    }
}

// Ukuran DEFAULT (dari manifest `grid`, dipakai widget yang belum pernah di-resize).
export function spanFor(surface) {
    return {
        colSpan: surface.grid?.colSpan ?? 1,
        rowSpan: surface.grid?.rowSpan ?? 1,
    };
}

// Ukuran MINIMUM saat resize (manifest `grid.minColSpan/minRowSpan`; fallback ke
// ukuran default sendiri kalau tak dideklarasikan — efeknya widget itu tak
// dapat resize handle sama sekali, mis. kartu rail metrics).
export function minSpanFor(surface) {
    const def = spanFor(surface);
    return {
        minColSpan: surface.grid?.minColSpan ?? def.colSpan,
        minRowSpan: surface.grid?.minRowSpan ?? def.rowSpan,
    };
}

// Posisi default widget yang belum pernah di-drag (fallback per-kind), supaya
// tampilan awal instalasi baru tak berantakan sebelum user mulai menata sendiri.
// Rail: kolom paling kanan, satu kartu per baris urut `order` + jeda 1 baris
// antar kartu. Overlay: posisi
// legacy hardcode per surface id, digeser supaya area-nya tidak bersinggungan
// dengan rail atau overlay lain (buffer 1 sel). Kombinasi ini membuat kondisi
// "baru install" (Setting kosong) sudah bebas overlap tanpa perlu findFreeSlot.
export const RAIL_ROW_GAP = 1;
const OVERLAY_DEFAULTS = {
    greeting: { col: 1, row: 0 },
    panel: { col: 7, row: 7 },
};

// Widget punya posisi TERSIMPAN (pernah di-drag) atau masih pakai fallback
// default? Dipakai WidgetHost.svelte untuk stacking rail otomatis (posisi
// default menyusun kartu berurutan berdasar rowSpan manifest) — widget yang
// sudah pernah di-drag posisinya TIDAK ikut di-restacking otomatis lagi.
export function hasSavedPosition(key, layout) {
    const saved = layout[key];
    return !!(saved && Number.isFinite(saved.col) && Number.isFinite(saved.row));
}

export function layoutFor(key, surface, layout) {
    const saved = layout[key];
    const def = spanFor(surface);
    const colSpan = Number.isFinite(saved?.colSpan) ? saved.colSpan : def.colSpan;
    const rowSpan = Number.isFinite(saved?.rowSpan) ? saved.rowSpan : def.rowSpan;

    if (saved && Number.isFinite(saved.col) && Number.isFinite(saved.row)) {
        return { col: saved.col, row: saved.row, colSpan, rowSpan };
    }

    if (surface.kind === 'rail') {
        const index = Math.max(0, (surface.order ?? 1) - 1);
        return { col: GRID_COLS - colSpan, row: index * (rowSpan + RAIL_ROW_GAP), colSpan, rowSpan };
    }

    const pos = OVERLAY_DEFAULTS[surface.id] ?? { col: 0, row: 0 };
    return { ...pos, colSpan, rowSpan };
}

export function clampToGrid(col, row, colSpan, rowSpan) {
    return {
        col: Math.min(Math.max(0, col), GRID_COLS - colSpan),
        row: Math.min(Math.max(0, row), GRID_ROWS - rowSpan),
    };
}

export function rectsOverlap(a, b) {
    return !(
        a.col + a.colSpan <= b.col ||
        a.col >= b.col + b.colSpan ||
        a.row + a.rowSpan <= b.row ||
        a.row >= b.row + b.rowSpan
    );
}

// Cari (col,row) TERDEKAT dari target yang: (a) dalam batas grid, (b) tidak
// overlap widget lain (`others`, sudah dikecualikan widget yang sedang
// di-drag/resize sendiri). Ring search menjauh dari target (jarak Chebyshev
// 0,1,2,...) — grid kecil (24x14=336 sel) jadi brute-force ring-by-ring murah,
// tak perlu struktur data rumit. Fallback: kalau grid penuh (tak ketemu slot
// bebas sama sekali), kembalikan target ter-clamp apa adanya — izinkan overlap
// sebagai last resort, drpd widget "macet" tak bisa diletakkan di mana pun.
export function findFreeSlot(target, span, others) {
    const fits = (col, row) => {
        if (col < 0 || row < 0 || col + span.colSpan > GRID_COLS || row + span.rowSpan > GRID_ROWS) {
            return false;
        }
        const candidate = { col, row, colSpan: span.colSpan, rowSpan: span.rowSpan };
        return !others.some((o) => rectsOverlap(candidate, o));
    };

    if (fits(target.col, target.row)) {
        return { col: target.col, row: target.row };
    }

    // Ring Chebyshev cuma menentukan RADIUS pencarian (murah, brute-force per
    // cincin) — di dalam satu cincin bisa ada banyak kandidat sama-sama valid
    // (mis. digeser lurus vs digeser diagonal), jadi kumpulkan semua kandidat
    // valid pada cincin itu dulu, baru pilih yang jarak EUCLIDEAN-nya paling
    // pendek ke target. Ini yang bikin widget "menempel pas" di tetangga
    // terdekat (geser lurus) alih-alih meloncat ke arah diagonal yang sama
    // "level"-nya tapi sebenarnya lebih jauh secara visual.
    const maxRadius = GRID_COLS + GRID_ROWS;
    for (let radius = 1; radius <= maxRadius; radius++) {
        let best = null;
        let bestDist = Infinity;
        for (let dRow = -radius; dRow <= radius; dRow++) {
            for (let dCol = -radius; dCol <= radius; dCol++) {
                if (Math.max(Math.abs(dRow), Math.abs(dCol)) !== radius) continue;
                const col = target.col + dCol;
                const row = target.row + dRow;
                if (!fits(col, row)) continue;
                const dist = dRow * dRow + dCol * dCol;
                if (dist < bestDist) {
                    bestDist = dist;
                    best = { col, row };
                }
            }
        }
        if (best) return best;
    }

    return clampToGrid(target.col, target.row, span.colSpan, span.rowSpan);
}
