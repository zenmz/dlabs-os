// Peta status `SigningRequest` -> { state (utk <StatusText>), label }.

const STATE = { pending: 'warn', issued: 'success', failed: 'danger' };

const LABEL = {
    pending: '◔ Menunggu tinjau',
    issued: '✓ Diterbitkan',
    failed: '✕ Gagal',
};

export function statusState(key) {
    return STATE[key] ?? 'neutral';
}

export function statusLabel(key) {
    return LABEL[key] ?? key;
}
