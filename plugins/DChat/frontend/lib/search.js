// One matching rule for the sidebar message search and the thread search, so a result always shows up after the jump.

export const SEARCH_MIN_CHARS = 2;
export const SEARCH_LIMIT = 50;

// Invite, card and system values are protocol text, and voice file names are generated.
export function searchableText(m, decode = (s) => s) {
    if (!m || m.sys || m.deleted || m.locked || m.invite || m.card) return '';
    if (m.file) return m.file.voice ? '' : m.file.name || '';
    return decode(m.text || '') || '';
}

export function matchMessage(m, query, decode) {
    const q = (query || '').trim().toLowerCase();
    return !!q && searchableText(m, decode).toLowerCase().includes(q);
}

export function snippetAround(text, query, radius = 24) {
    const flat = (text || '').replace(/\s+/g, ' ').trim();
    const q = (query || '').replace(/\s+/g, ' ').trim();
    const at = flat.toLowerCase().indexOf(q.toLowerCase());
    if (!q || at < 0) return flat.slice(0, radius * 2);
    const from = Math.max(0, at - radius);
    const to = Math.min(flat.length, at + q.length + radius);
    return (from > 0 ? '…' : '') + flat.slice(from, to) + (to < flat.length ? '…' : '');
}

export function searchConversations(convs, messagesOf, query, decode, limit = SEARCH_LIMIT) {
    if ((query || '').trim().length < SEARCH_MIN_CHARS) return { hits: [], capped: false };
    const all = [];
    for (const conv of convs) {
        for (const m of messagesOf(conv.topic) ?? []) if (matchMessage(m, query, decode)) all.push({ conv, m });
    }
    all.sort((a, b) => b.m.sent_at - a.m.sent_at);
    const hits = all.slice(0, limit).map((h) => ({ ...h, snippet: snippetAround(searchableText(h.m, decode), query) }));
    return { hits, capped: all.length > limit };
}
