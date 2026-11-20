// Pure helpers for the in-memory thread: ordering, lookup index, and own-echo reconciliation.

export const msgKey = (author, ts) => `${author}:${ts}`;

export const orderTs = (m) => m.server_ts ?? m.sent_at;

/** Insert `msg` keeping `list` ordered by orderTs; equal timestamps go after existing ones, like a stable sort. */
export function insertSorted(list, msg) {
    const t = orderTs(msg);
    const n = list.length;
    if (n === 0 || orderTs(list[n - 1]) <= t) {
        list.push(msg);
        return n;
    }
    let lo = 0;
    let hi = n;
    while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (orderTs(list[mid]) <= t) lo = mid + 1;
        else hi = mid;
    }
    list.splice(lo, 0, msg);
    return lo;
}

/** Map `author:server_ts` → message, for messages that already have a server identity. */
export function indexList(list) {
    const idx = new Map();
    for (const m of list) {
        if (m.server_ts != null) idx.set(msgKey(m.author, m.server_ts), m);
    }
    return idx;
}

const STATUS_RANK = { sending: 0, queued: 1, sent: 2, delivered: 3, read: 4 };

/** WhatsApp rule: delivered/read only once every other member has; never moves a status backwards. */
export function receiptStatus(m, others) {
    if (m.status === 'failed') return m.status;
    const readBy = m.readBy ?? new Set();
    const deliveredBy = m.deliveredBy ?? new Set();
    // Receipts from someone who has since left the group must not complete the count.
    const all = (set) => (others.length ? others.every((id) => set.has(id)) : set.size > 0);
    const got = { has: (id) => readBy.has(id) || deliveredBy.has(id), size: readBy.size + deliveredBy.size };
    const target = all(readBy) ? 'read' : all(got) ? 'delivered' : null;
    if (!target) return m.status;
    return (STATUS_RANK[m.status] ?? 0) < STATUS_RANK[target] ? target : m.status;
}

// The send response can lag the echo, so text is the fallback; a failed bubble only wins when no live one matches.
export function findOwnEcho(list, myId, ts, text) {
    let failed = null;
    let live = null;
    for (const m of list) {
        if (!m._pending || m._echoed || m.author !== myId) continue;
        if (m.server_ts === ts) return m;
        if (m.server_ts != null || m.text !== text) continue;
        if (m.status === 'failed') failed ??= m;
        else live ??= m;
    }
    return live ?? failed;
}
