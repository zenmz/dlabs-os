export function formatBytes(bytes) {
    const n = Number(bytes) || 0;
    if (n < 1024) return `${n} B`;
    if (n < 1048576) return `${(n / 1024).toFixed(0)} KB`;
    return `${(n / 1048576).toFixed(1)} MB`;
}

export function stateVariant(state) {
    if (state === 'done') return 'success';
    if (state === 'failed' || state === 'declined' || state === 'expired') return 'danger';
    if (state === 'installing' || state === 'sent' || state === 'accepted') return 'info';
    return 'warning';
}
