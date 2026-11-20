export const WINDOW_TITLE_MAX = 200;

/** Storable window title, or `null` when it is not displayable text (empty, non-string). */
export function cleanWindowTitle(raw) {
    if (typeof raw !== 'string') return null;
    const title = raw.replace(/\s+/g, ' ').trim().slice(0, WINDOW_TITLE_MAX);
    return title === '' ? null : title;
}
