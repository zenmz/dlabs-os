// Pure format and identity helpers (no state / p2p), shared across DChat components.

/** Long endpoint ID → compact `655b991c…8cfa`. */
export function shortId(id) {
    return id ? id.slice(0, 8) + '…' + id.slice(-4) : '';
}

/** Stable per-sender color (groups): hash of endpoint_id → hue 0..359. */
export function senderHue(id) {
    let h = 0;
    for (let i = 0; i < (id || '').length; i++) h = (h * 31 + id.charCodeAt(i)) % 360;
    return h;
}

/** Local message id (client uuid); fallback when crypto.randomUUID is unavailable. */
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

/** Package delivery state → Badge variant. */
export function stateVariant(state) {
    if (state === 'done') return 'success';
    if (state === 'failed' || state === 'declined' || state === 'expired') return 'danger';
    if (state === 'installing' || state === 'sent' || state === 'accepted') return 'info';
    return 'warning';
}
