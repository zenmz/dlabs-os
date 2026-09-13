// Mention @ di grup — konvensi teks: di kabel `@[<endpoint_id>]`, di composer `@Nama`.
// Fungsi MURNI; dependensi (daftar mention terpilih, resolver nama, myId) diinjeksi via
// argumen. Konvensi WAJIB identik legacy (interop wire `dchat`).

export const MENTION_RE = /@\[([0-9a-f]{64})\]/g;

/**
 * `@Nama` (dipilih dari menu) → `@[id]` utk dikirim. `mentions` = [{id,name}] yg BENAR dipilih
 * user; nama terpanjang dulu supaya "@Budi" tak menimpa "@Budi Santoso". Ketikan @sembarang
 * tanpa pilih = teks biasa (jujur, bukan mention palsu).
 */
export function encodeMentions(text, mentions = []) {
    let out = text;
    const sorted = [...mentions].sort((a, b) => b.name.length - a.name.length);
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
    MENTION_RE.lastIndex = 0;
    while ((m = MENTION_RE.exec(text || ''))) {
        if (m.index > last) parts.push({ t: 'text', v: text.slice(last, m.index) });
        parts.push({ t: 'mention', id: m[1], me: m[1] === myId });
        last = m.index + m[0].length;
    }
    if (last < (text || '').length) parts.push({ t: 'text', v: text.slice(last) });
    return parts;
}

/** True kalau teks menyebut DIRI KITA (badge @ + highlight daftar). */
export function mentionsMe(text, myId) {
    return typeof text === 'string' && text.includes('@[' + myId + ']');
}
