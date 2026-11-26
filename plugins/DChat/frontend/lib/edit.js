// `edit:{author}:{ts}` = {text, at}: a separate key because a mailbox fold re-puts `msg:` with the original value and can win the CRDT merge.

export const EDIT_PREFIX = 'edit:';

export function editKey(author, ts) {
    return `${EDIT_PREFIX}${author}:${ts}`;
}

/** @returns {{author: string, ts: number}|null} */
export function parseEditKey(key) {
    if (typeof key !== 'string' || !key.startsWith(EDIT_PREFIX)) return null;
    const rest = key.slice(EDIT_PREFIX.length);
    const idx = rest.lastIndexOf(':');
    if (idx <= 0) return null;
    const ts = Number(rest.slice(idx + 1));
    return Number.isFinite(ts) ? { author: rest.slice(0, idx), ts } : null;
}

export function editedText(value) {
    return value && typeof value === 'object' && typeof value.text === 'string' ? value.text : null;
}

/** The message value as it should be read: an edit wins over any re-put of the original. */
export function withEdit(value, text) {
    if (text == null || !value || typeof value !== 'object' || value.deleted || value.sys) return value;
    return { ...value, text, edited: true };
}
