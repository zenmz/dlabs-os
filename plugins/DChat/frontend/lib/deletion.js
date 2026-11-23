// `del:{author}:{ts}` = {by}: a separate key because a mailbox fold re-puts `msg:` with the original value and can win the CRDT merge.

export const DEL_PREFIX = 'del:';

export function delKey(author, ts) {
    return `${DEL_PREFIX}${author}:${ts}`;
}

/** @returns {{author: string, ts: number}|null} */
export function parseDelKey(key) {
    if (typeof key !== 'string' || !key.startsWith(DEL_PREFIX)) return null;
    const rest = key.slice(DEL_PREFIX.length);
    const idx = rest.lastIndexOf(':');
    if (idx <= 0) return null;
    const ts = Number(rest.slice(idx + 1));
    return Number.isFinite(ts) ? { author: rest.slice(0, idx), ts } : null;
}

export function deletedBy(value) {
    return value && typeof value === 'object' && typeof value.by === 'string' ? value.by : null;
}

// `by` is a claim the doc cannot prove, so it is checked against the receiver's own admin list.
export function deletionAllowed(by, author, admins) {
    if (!by || !author) return false;
    if (by === author) return true;
    return Array.isArray(admins) && admins.includes(by);
}
