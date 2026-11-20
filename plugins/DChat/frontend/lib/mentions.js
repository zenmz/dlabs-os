// @ mentions in groups — a text convention: `@[<endpoint_id>]` on the wire, `@Name` in the composer.
// Pure functions; the chosen mention list, name resolver, and myId are injected as arguments.
// The wire format must stay the same so other peers can still read it.

export const MENTION_RE = /@\[([0-9a-f]{64})\]/g;

// `@semua` stays plain text on the wire, so peers without this feature still read it as written.
export const MENTION_ALL_ID = 'all';
export const MENTION_ALL_NAME = 'semua';
const ALL_RE = /(?<![^\s])@semua(?![\p{L}\p{N}_])/iu;
const PARTS_RE = /@\[([0-9a-f]{64})\]|(?<![^\s])@semua(?![\p{L}\p{N}_])/giu;

/**
 * `@Name` (picked from the menu) → `@[id]` for sending. `mentions` = [{id,name}] actually picked by the user;
 * the longest names are processed first so "@Budi" does not overwrite "@Budi Santoso".
 * Typing @anything without picking stays plain text.
 */
export function encodeMentions(text, mentions = []) {
    let out = text;
    const sorted = mentions.filter((mn) => mn.id !== MENTION_ALL_ID).sort((a, b) => b.name.length - a.name.length);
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
    PARTS_RE.lastIndex = 0;
    while ((m = PARTS_RE.exec(text || ''))) {
        if (m.index > last) parts.push({ t: 'text', v: text.slice(last, m.index) });
        if (m[1]) parts.push({ t: 'mention', id: m[1], me: m[1] === myId });
        else parts.push({ t: 'mention', id: MENTION_ALL_ID, all: true, me: true });
        last = m.index + m[0].length;
    }
    if (last < (text || '').length) parts.push({ t: 'text', v: text.slice(last) });
    return parts;
}

/** True if the text mentions US, directly or via `@semua` (@ badge + list highlight). */
export function mentionsMe(text, myId) {
    return typeof text === 'string' && (text.includes('@[' + myId + ']') || ALL_RE.test(text));
}
