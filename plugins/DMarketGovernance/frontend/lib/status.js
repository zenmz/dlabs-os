// Peta status domain → { state (utk <StatusText>/<StatusDot>), label (teks badge) }.
// Cuma domain `proposal` — satu-satunya yang dipakai plugin ini. Pola sama
// dengan lib/status.js di plugin DMarket lain (dmarket-admin sebelum dipecah).

const STATE = {
    proposal: { draft: 'neutral', collecting: 'warn', thresholdReached: 'success', applied: 'success' },
};

const LABEL = {
    proposal: {
        draft: '◇ Draft proposal',
        collecting: '◔ Mengumpulkan',
        thresholdReached: '◔ Threshold tercapai',
        applied: '✓ Applied',
    },
};

export function statusState(domain, key) {
    return STATE[domain]?.[key] ?? 'neutral';
}

export function statusLabel(domain, key) {
    return LABEL[domain]?.[key] ?? key;
}
