export function statusFor(pct, { warn = 75, high = 90 } = {}) {
    if (pct === null || pct === undefined) return { label: 'Menunggu…', color: 'var(--dlabsos-status-muted)' };
    if (pct >= high) return { label: 'Tinggi', color: 'var(--dlabsos-danger)' };
    if (pct >= warn) return { label: 'Sibuk', color: 'var(--dlabsos-warn)' };
    return { label: 'Optimal', color: 'var(--dlabsos-green)' };
}

export function formatGB(bytes) {
    if (bytes === null || bytes === undefined) return '—';
    return (bytes / 1024 ** 3).toFixed(1);
}
