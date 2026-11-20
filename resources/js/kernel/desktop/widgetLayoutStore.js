import { get, writable } from 'svelte/store';
import { warn } from '../lib/log.js';

// Widget grid layout (rail + overlay) is stored server-side via Setting (key widget_layout) so MCP tools and other browsers see it; this store is an in-memory cache.
// Entry per key: { col, row, colSpan, rowSpan }; spans differ from the manifest default only after a resize.
export const GRID_COLS = 24;
export const GRID_ROWS = 14;

export const widgetLayout = writable({});

export async function loadWidgetLayout() {
    try {
        const res = await fetch('/api/widget-layout');
        const data = await res.json();
        widgetLayout.set(data.layout ?? {});
    } catch (e) {
        // Fetch failed (e.g. offline): widgets keep their default positions.
        warn('widgetLayoutStore', 'failed to load widget layout', e);
    }
}

// Merge a partial patch (drag or resize) into the existing entry, then PUT the whole object.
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
        // Save failed: the new layout still applies this session, just not persisted.
        warn('widgetLayoutStore', 'failed to save widget layout', e);
    }
}

// DEFAULT size (manifest `grid`) for widgets never resized.
export function spanFor(surface) {
    return {
        colSpan: surface.grid?.colSpan ?? 1,
        rowSpan: surface.grid?.rowSpan ?? 1,
    };
}

// MINIMUM resize size (manifest `grid.minColSpan/minRowSpan`); falls back to the default size, which means no resize handle.
export function minSpanFor(surface) {
    const def = spanFor(surface);
    return {
        minColSpan: surface.grid?.minColSpan ?? def.colSpan,
        minRowSpan: surface.grid?.minRowSpan ?? def.rowSpan,
    };
}

// Default position for widgets never dragged: rail = rightmost column, one card per row in `order` with a 1-row gap; overlay = legacy per-surface positions offset to avoid overlap.
export const RAIL_ROW_GAP = 1;
const OVERLAY_DEFAULTS = {
    greeting: { col: 1, row: 0 },
    panel: { col: 7, row: 7 },
};

// Has a saved position (was dragged) or still uses the default? Used by WidgetHost.svelte for automatic rail stacking.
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

// Nearest (col,row) to the target inside the grid and not overlapping `others`; falls back to the clamped target (overlap allowed) when the grid is full.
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

    // Ring search bounds the radius; collect all valid candidates in the ring and pick the shortest Euclidean distance so widgets snap to the closest neighbour.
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
