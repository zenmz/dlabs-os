// Desktop icon grid: cell sizing, pixel<->cell conversion, free-cell search, rubber-band and tidy. Pure logic, no DOM.
// Column 0 is the leftmost AVAILABLE column, growing right; the right edge is occupied by the widget rail.
// `left` is the width reserved for the dock, measured by the caller from the real rail.

export const CELL_W = 88;
export const CELL_H = 96;
export const EDGE_MARGIN = 16;

// Columns and rows that fit the desktop area; `top` leaves room for the taskbar that can show/hide.
export function gridMetrics({ width, height, top = 0, left = 0 }) {
    const usableW = Math.max(0, width - left - EDGE_MARGIN * 2);
    const usableH = Math.max(0, height - top - EDGE_MARGIN * 2);

    return {
        cols: Math.max(1, Math.floor(usableW / CELL_W)),
        rows: Math.max(1, Math.floor(usableH / CELL_H)),
        top,
        left,
        width,
        height,
    };
}

// Sel → kotak pixel (koordinat viewport).
export function cellToRect({ col, row }, metrics) {
    return {
        left: metrics.left + EDGE_MARGIN + col * CELL_W,
        top: metrics.top + EDGE_MARGIN + row * CELL_H,
        width: CELL_W,
        height: CELL_H,
    };
}

// Pixel point to nearest cell, clamped into the grid.
export function pointToCell({ x, y }, metrics) {
    const col = Math.floor((x - metrics.left - EDGE_MARGIN) / CELL_W);
    const row = Math.floor((y - metrics.top - EDGE_MARGIN) / CELL_H);

    return clampCell({ col, row }, metrics);
}

export function clampCell({ col, row }, metrics) {
    return {
        col: Math.min(Math.max(0, col), metrics.cols - 1),
        row: Math.min(Math.max(0, row), metrics.rows - 1),
    };
}

const cellKey = ({ col, row }) => `${col}:${row}`;

// Nearest free cell to the target; ties within a Chebyshev ring go to the shortest Euclidean distance.
// Grid full: return the clamped target as-is and allow stacking rather than leaving the icon unplaceable.
export function findFreeCell(target, occupied, metrics) {
    const taken = occupied instanceof Set ? occupied : new Set(occupied.map(cellKey));
    const start = clampCell(target, metrics);

    const fits = (col, row) =>
        col >= 0 && row >= 0 && col < metrics.cols && row < metrics.rows && ! taken.has(`${col}:${row}`);

    if (fits(start.col, start.row)) return start;

    const maxRadius = metrics.cols + metrics.rows;
    for (let radius = 1; radius <= maxRadius; radius++) {
        let best = null;
        let bestDist = Infinity;

        for (let dRow = -radius; dRow <= radius; dRow++) {
            for (let dCol = -radius; dCol <= radius; dCol++) {
                if (Math.max(Math.abs(dRow), Math.abs(dCol)) !== radius) continue;

                const col = start.col + dCol;
                const row = start.row + dRow;
                if (! fits(col, row)) continue;

                const dist = dCol * dCol + dRow * dRow;
                if (dist < bestDist) {
                    bestDist = dist;
                    best = { col, row };
                }
            }
        }

        if (best) return best;
    }

    return start;
}

// Slugs whose tile intersects the rubber-band box; partial overlap counts, like Finder.
export function cellsInRect(items, rect, metrics) {
    const x1 = Math.min(rect.x1, rect.x2);
    const x2 = Math.max(rect.x1, rect.x2);
    const y1 = Math.min(rect.y1, rect.y2);
    const y2 = Math.max(rect.y1, rect.y2);

    return items
        .filter((item) => {
            const box = cellToRect(item, metrics);

            return ! (
                box.left + box.width <= x1 ||
                box.left >= x2 ||
                box.top + box.height <= y1 ||
                box.top >= y2
            );
        })
        .map((item) => item.slug);
}

// Tidy: re-lay out from top-left, filling down first then across; incoming slug order is preserved.
export function arrangeAll(items, metrics) {
    return items.map((item, i) => ({
        ...item,
        col: Math.floor(i / metrics.rows),
        row: i % metrics.rows,
    }));
}

// Move the whole selection by the same cell offset, then resolve collisions one by one; non-moved icons are fixed obstacles.
export function moveSelection(items, selectedSlugs, delta, metrics) {
    const selected = new Set(selectedSlugs);
    const taken = new Set(items.filter((i) => ! selected.has(i.slug)).map(cellKey));

    return items.map((item) => {
        if (! selected.has(item.slug)) return item;

        const spot = findFreeCell(
            { col: item.col + delta.col, row: item.row + delta.row },
            taken,
            metrics
        );
        taken.add(cellKey(spot));

        return { ...item, ...spot };
    });
}

// First free cell in column reading order (top-left down, then right); used when adding a shortcut from the menu.
export function firstFreeCell(items, metrics) {
    const taken = new Set(items.map(cellKey));

    for (let col = 0; col < metrics.cols; col++) {
        for (let row = 0; row < metrics.rows; row++) {
            if (! taken.has(`${col}:${row}`)) return { col, row };
        }
    }

    return { col: 0, row: 0 };
}
