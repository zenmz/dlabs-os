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
