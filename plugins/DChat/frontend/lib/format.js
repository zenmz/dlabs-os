// Helper format & identitas murni (tanpa state / p2p) — dipakai lintas komponen DChat.

/** Endpoint ID panjang → tampil ringkas `655b991c…8cfa`. */
export function shortId(id) {
    return id ? id.slice(0, 8) + '…' + id.slice(-4) : '';
}

/** Warna stabil per pengirim (grup): hash endpoint_id → hue 0..359. */
export function senderHue(id) {
    let h = 0;
    for (let i = 0; i < (id || '').length; i++) h = (h * 31 + id.charCodeAt(i)) % 360;
    return h;
}

/** ID pesan lokal (client-uuid) — fallback kalau crypto.randomUUID tak tersedia. */
export function uuid() {
    return globalThis.crypto?.randomUUID
        ? crypto.randomUUID()
        : 'm-' + Date.now() + '-' + Math.random().toString(16).slice(2);
}

export function formatBytes(bytes) {
    const n = Number(bytes) || 0;
    if (n < 1024) return `${n} B`;
    if (n < 1048576) return `${(n / 1024).toFixed(0)} KB`;
    return `${(n / 1048576).toFixed(1)} MB`;
}

/** Keadaan kiriman paket → varian Badge. */
export function stateVariant(state) {
    if (state === 'done') return 'success';
    if (state === 'failed' || state === 'declined' || state === 'expired') return 'danger';
    if (state === 'installing' || state === 'sent' || state === 'accepted') return 'info';
    return 'warning';
}
