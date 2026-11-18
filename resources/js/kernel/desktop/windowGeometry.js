export const VIEWPORT_MARGIN = 0;
export const MIN_VISIBLE = 96;
export const TITLEBAR_GRIP = 40;

// Ketat: seluruh window di dalam viewport; kalau lebih besar, pojok kiri-atas tetap terlihat.
export function clampInside(win, vw, vh) {
    const x = Math.min(Math.max(win.x, VIEWPORT_MARGIN), Math.max(VIEWPORT_MARGIN, vw - win.width - VIEWPORT_MARGIN));
    const y = Math.min(Math.max(win.y, VIEWPORT_MARGIN), Math.max(VIEWPORT_MARGIN, vh - win.height - VIEWPORT_MARGIN));
    return { ...win, x, y };
}

// Longgar ala OS: window boleh keluar sebagian selama titlebar masih teraih.
export function clampPosition(win, vw, vh) {
    const x = Math.min(Math.max(win.x, MIN_VISIBLE - win.width), vw - MIN_VISIBLE);
    const y = Math.min(Math.max(win.y, 0), vh - TITLEBAR_GRIP);
    return { ...win, x, y };
}
