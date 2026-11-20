export function statusFor(pct, { warn = 75, high = 90 } = {}) {
    if (pct === null || pct === undefined) return { labelKey: 'metrics.status.waiting', color: 'var(--dlabsos-status-muted)' };
    if (pct >= high) return { labelKey: 'metrics.status.high', color: 'var(--dlabsos-danger)' };
    if (pct >= warn) return { labelKey: 'metrics.status.busy', color: 'var(--dlabsos-warn)' };
    return { labelKey: 'metrics.status.optimal', color: 'var(--dlabsos-green)' };
}

export function formatGB(bytes) {
    if (bytes === null || bytes === undefined) return '—';
    return (bytes / 1024 ** 3).toFixed(1);
}
