// @ mentions in groups, a text convention: `@[<endpoint_id>]` on the wire, `@Name` in the composer. Pure functions; dependencies (selected mentions, name resolver, myId) are injected as arguments. The convention MUST stay identical to legacy (`dchat` wire interop).

export const MENTION_RE = /@\[([0-9a-f]{64})\]/g;

/** `@Name` (picked from the menu) → `@[id]` for sending. `mentions` = [{id,name}] the user REALLY picked; longest name first so "@Budi" does not overwrite "@Budi Santoso". A typed @anything without picking stays plain text (honest, no fake mention). */
export function encodeMentions(text, mentions = []) {
    let out = text;
    const sorted = [...mentions].sort((a, b) => b.name.length - a.name.length);
    for (const mn of sorted) out = out.split('@' + mn.name).join('@[' + mn.id + ']');
    return out;
}

/** `@[id]` → flat `@Name` (list preview). `resolveName(id)` → display name. */
export function decodeMentions(text, resolveName) {
    if (!text) return text;
    return text.replace(MENTION_RE, (_, id) => '@' + resolveName(id));
}

/** Split text into {t:'text'|'mention', ...} segments for highlighted bubble rendering. */
export function renderMentionParts(text, myId) {
    const parts = [];
    let last = 0, m;
    MENTION_RE.lastIndex = 0;
    while ((m = MENTION_RE.exec(text || ''))) {
        if (m.index > last) parts.push({ t: 'text', v: text.slice(last, m.index) });
        parts.push({ t: 'mention', id: m[1], me: m[1] === myId });
        last = m.index + m[0].length;
    }
    if (last < (text || '').length) parts.push({ t: 'text', v: text.slice(last) });
    return parts;
}

/** True when the text mentions US (@ badge + list highlight). */
export function mentionsMe(text, myId) {
    return typeof text === 'string' && text.includes('@[' + myId + ']');
}
