// Mention @ di grup — konvensi teks: di wire `@[<endpoint_id>]`, di composer `@Nama`.
// Fungsi murni; daftar mention terpilih, resolver nama, dan myId diinjeksi lewat argumen.
// Format wire mesti tetap sama supaya peer lain tetap bisa membacanya.

export const MENTION_RE = /@\[([0-9a-f]{64})\]/g;

// `@semua` stays plain text on the wire, so peers without this feature still read it as written.
export const MENTION_ALL_ID = 'all';
export const MENTION_ALL_NAME = 'semua';
const ALL_RE = /(?<![^\s])@semua(?![\p{L}\p{N}_])/iu;
const PARTS_RE = /@\[([0-9a-f]{64})\]|(?<![^\s])@semua(?![\p{L}\p{N}_])/giu;

/**
 * `@Nama` (dipilih dari menu) → `@[id]` untuk dikirim. `mentions` = [{id,name}] yang benar-benar
 * dipilih user; nama terpanjang diproses dulu supaya "@Budi" tidak menimpa "@Budi Santoso".
 * Ketikan @sembarang tanpa dipilih tetap teks biasa.
 */
export function encodeMentions(text, mentions = []) {
    let out = text;
    const sorted = mentions.filter((mn) => mn.id !== MENTION_ALL_ID).sort((a, b) => b.name.length - a.name.length);
    for (const mn of sorted) out = out.split('@' + mn.name).join('@[' + mn.id + ']');
    return out;
}

/** `@[id]` → `@Nama` datar (preview daftar). `resolveName(id)` → nama tampilan. */
export function decodeMentions(text, resolveName) {
    if (!text) return text;
    return text.replace(MENTION_RE, (_, id) => '@' + resolveName(id));
}

/** Pecah teks jadi segmen {t:'text'|'mention', ...} utk render bubble ter-highlight. */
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

/** True kalau teks menyebut DIRI KITA, langsung atau lewat `@semua` (badge @ + highlight daftar). */
export function mentionsMe(text, myId) {
    return typeof text === 'string' && (text.includes('@[' + myId + ']') || ALL_RE.test(text));
}
