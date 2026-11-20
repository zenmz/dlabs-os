// Places cursor-anchored floating layers (context menus) inside the viewport; anchored layers should use bits-ui instead.

/** Minimum safe distance from the viewport edge (px). */
export const DEFAULT_MARGIN = 8;

/** Places a `width`x`height` box at (`x`,`y`): normal direction, else flip to the opposite side, else clamp. `maxHeight` is non-null only when the box is taller than the available space (consumer must set overflow-y:auto). */
export function placeAtPoint({ x, y, width, height, viewport, margin = DEFAULT_MARGIN }) {
    const vw = Math.max(0, viewport?.w ?? 0);
    const vh = Math.max(0, viewport?.h ?? 0);
    const w = Math.max(0, width ?? 0);
    const h = Math.max(0, height ?? 0);

    return {
        x: axis(x, w, vw, margin),
        y: axis(y, h, vh, margin),
        // Available space comes from the widest side; a taller box cannot be saved by placement, so it must scroll.
        maxHeight: h > 0 && h > widestSpan(y, vh, margin) ? Math.max(0, vh - margin * 2) : null,
    };
}

/** Keeps a draggable box inside its bounds; no flip, so it follows the pointer. `bounds` is the positioned container (or the viewport for fixed). */
export function clampToBounds({ x, y, width, height, bounds, margin = DEFAULT_MARGIN }) {
    return {
        x: clampAxis(x, Math.max(0, width ?? 0), Math.max(0, bounds?.w ?? 0), margin),
        y: clampAxis(y, Math.max(0, height ?? 0), Math.max(0, bounds?.h ?? 0), margin),
    };
}

// A box larger than its bounds stays at the start edge, where title and buttons are.
function clampAxis(point, size, extent, margin) {
    const min = margin;
    const max = extent - size - margin;
    if (max < min) return min;
    return Math.min(max, Math.max(min, point));
}

// One axis, shared by x and y.
function axis(point, size, extent, margin) {
    const min = margin;
    const max = extent - size - margin;

    // Box larger than the viewport: pin to the start edge and let the consumer scroll; a negative `max` would push it off-screen.
    if (max < min) return min;

    if (point <= max) return Math.max(min, point);

    const flipped = point - size;
    if (flipped >= min) return flipped;

    return max;
}

// Widest space around `point` along the axis of length `extent`.
function widestSpan(point, extent, margin) {
    const after = extent - point - margin;
    const before = point - margin;
    return Math.max(after, before, 0);
}
