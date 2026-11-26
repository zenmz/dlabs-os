export const VIEWPORT_MARGIN = 0;
export const MIN_VISIBLE = 96;
export const TITLEBAR_GRIP = 40;

// Strict: the whole window stays inside the viewport; if larger, the top-left corner stays visible.
export function clampInside(win, vw, vh) {
    const x = Math.min(Math.max(win.x, VIEWPORT_MARGIN), Math.max(VIEWPORT_MARGIN, vw - win.width - VIEWPORT_MARGIN));
    const y = Math.min(Math.max(win.y, VIEWPORT_MARGIN), Math.max(VIEWPORT_MARGIN, vh - win.height - VIEWPORT_MARGIN));
    return { ...win, x, y };
}

// Loose, OS-style: a window may leave partly as long as the titlebar stays reachable.
export function clampPosition(win, vw, vh) {
    const x = Math.min(Math.max(win.x, MIN_VISIBLE - win.width), vw - MIN_VISIBLE);
    const y = Math.min(Math.max(win.y, 0), vh - TITLEBAR_GRIP);
    return { ...win, x, y };
}

export const CASCADE_STEP = 24;
export const CASCADE_MAX = 6;

// Recovery for windows pushed off-screen: normal, visible windows are re-centred in the area right of `left` (the dock) and cascaded in z-order; others are returned untouched.
export function centerWindows(list, vw, vh, left = 0) {
    const movable = list.filter((w) => (w.mode ?? 'normal') === 'normal' && !w.minimized).sort((a, b) => a.zIndex - b.zIndex);
    const steps = Math.min(movable.length, CASCADE_MAX) - 1;
    const area = vw - left;
    const placed = new Map(
        movable.map((w, i) => {
            const offset = (i % CASCADE_MAX) * CASCADE_STEP - (steps * CASCADE_STEP) / 2;
            const x = Math.round(left + (area - w.width) / 2 + offset);
            const y = Math.round((vh - w.height) / 2 + offset);
            const inside = clampInside({ ...w, x, y }, vw, vh);
            return [w.id, { ...inside, x: w.width <= area ? Math.max(inside.x, left) : inside.x }];
        }),
    );
    return list.map((w) => placed.get(w.id) ?? w);
}
