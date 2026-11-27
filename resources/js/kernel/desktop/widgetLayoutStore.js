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

// Rail cards stacked flush against the right edge with no gap, in `order`, keeping their sizes; overlays stay put unless the stack now covers them.
export function stackRailsRight(surfaces, layout) {
    const keyOf = (s) => `${s.slug}:${s.id}`;
    const byOrder = (a, b) => (a.order ?? 0) - (b.order ?? 0);
    const visible = surfaces.filter((s) => !isWidgetHidden(keyOf(s), layout));
    const rails = visible.filter((s) => s.kind === 'rail').sort(byOrder);
    const overlays = visible.filter((s) => s.kind === 'overlay');
    const next = { ...layout };
    const placed = [];
    let row = 0;

    for (const s of rails) {
        const key = keyOf(s);
        const { colSpan, rowSpan } = layoutFor(key, s, layout);
        const col = GRID_COLS - colSpan;
        const pos = row + rowSpan <= GRID_ROWS ? { col, row } : findFreeSlot({ col, row: GRID_ROWS - rowSpan }, { colSpan, rowSpan }, placed);
        row += rowSpan;
        placed.push({ ...pos, colSpan, rowSpan });
        next[key] = { ...layout[key], ...pos, colSpan, rowSpan };
    }

    for (const s of overlays) {
        const key = keyOf(s);
        const box = layoutFor(key, s, layout);
        const pos = placed.some((p) => rectsOverlap(box, p)) ? findFreeSlot(box, box, placed) : { col: box.col, row: box.row };
        placed.push({ ...box, ...pos });
        next[key] = { ...layout[key], ...pos, colSpan: box.colSpan, rowSpan: box.rowSpan };
    }

    return next;
}

// True when every visible rail already sits where stackRailsRight would put it, so the menu can offer the opposite action.
export function railsAreStacked(surfaces, layout) {
    const keyOf = (s) => `${s.slug}:${s.id}`;
    const rails = surfaces.filter((s) => s.kind === 'rail' && !isWidgetHidden(keyOf(s), layout));
    if (rails.length === 0) return false;
    const stacked = stackRailsRight(surfaces, layout);
    return rails.every((s) => {
        const key = keyOf(s);
        const now = layout[key];
        return Number.isFinite(now?.col) && now.col === stacked[key].col && now.row === stacked[key].row;
    });
}

// Back to manifest/default geometry; only the hidden flags survive.
export function defaultWidgetLayout(layout) {
    return Object.fromEntries(
        Object.entries(layout)
            .filter(([, v]) => v?.hidden === true)
            .map(([k]) => [k, { hidden: true }]),
    );
}

export async function applyWidgetLayout(next) {
    widgetLayout.set(next);
    try {
        await fetch('/api/widget-layout', {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ layout: next }),
        });
    } catch (e) {
        warn('widgetLayoutStore', 'failed to save widget layout', e);
    }
}

export function setWidgetHidden(key, hidden) {
    return saveWidgetLayout(key, { hidden });
}

export const isWidgetHidden = (key, layout) => layout?.[key]?.hidden === true;

// DEFAULT size (manifest `grid`) for widgets never resized.
export function spanFor(surface) {
    return {
        colSpan: surface.grid?.colSpan ?? 1,
        rowSpan: surface.grid?.rowSpan ?? 1,
    };
}

// MINIMUM resize size (manifest `grid.minColSpan/minRowSpan`); falls back to the default size, so such widgets can only grow.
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
    // greeting sits right above the chat panel, both centred on column 11
    greeting: { col: 8, row: 3 },
    panel: { col: 6, row: 8 },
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
// Resize keeps the edge opposite the handle fixed and walks the dragged edges one cell at a time from `start`, stopping before the first neighbour, so the widget never moves.
export function clampResizeBox(start, target, { west = false, north = false } = {}, others = []) {
    // Neighbours already overlapping at the start (legacy layouts) are not walls, otherwise nothing could resize.
    const walls = others.filter((o) => !rectsOverlap(start, o));
    const free = (box) => !walls.some((o) => rectsOverlap(box, o));
    const walk = (from, to, make) => {
        let best = make(from);
        for (let k = from; k !== to; ) {
            k += to > k ? 1 : -1;
            const candidate = make(k);
            if (!free(candidate)) break;
            best = candidate;
        }
        return best;
    };

    const cols = walk(start.colSpan, target.colSpan, (k) => ({
        ...start,
        colSpan: k,
        col: west ? start.col + start.colSpan - k : start.col,
    }));
    return walk(start.rowSpan, target.rowSpan, (k) => ({
        ...cols,
        rowSpan: k,
        row: north ? start.row + start.rowSpan - k : start.row,
    }));
}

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
