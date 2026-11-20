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
