// Dock rail placement (icon size, columns, when to scroll) plus the drag-reorder insert comparator.

export const DOCK_ICON_MAX = 48; // 3rem
export const DOCK_ICON_MIN = 32; // 2rem
export const DOCK_GAP_MAX = 13.6; // 0.85rem
export const DOCK_GAP_MIN = 6; // 0.375rem
export const DOCK_MAX_COLS = 2;

// Total rail height for one size candidate; Launchpad and DSystem rows always span all columns.
function railHeight({ appCount, hasSystem, cols, icon, gap }) {
    const appRows = Math.ceil(appCount / cols);
    const rows = 1 + appRows + (hasSystem ? 1 : 0);
    // Each divider adds a thin row plus one extra gap (below Launchpad, above DSystem)
    const dividers = 1 + (hasSystem ? 1 : 0);
    const gaps = Math.max(0, rows + dividers - 1);

    return rows * icon + dividers + gaps * gap;
}

// Linear icon+gap interpolation between max and min; null if even the minimum overflows.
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

// Degrade order: shrink in one column, then two columns, then scroll (a wider rail eats desktop area).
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

// Insert index for the dragged item in READING order (rows first); comparing only midpoint Y breaks with two columns.
// `rects` = the OTHER items in render order; items are on one row when their centers are within half a box height.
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
