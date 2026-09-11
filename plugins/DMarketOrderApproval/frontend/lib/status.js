// Peta status domain order → { state (utk <StatusText>/<StatusDot>), label (teks badge) }.
// Key SAMA PERSIS `DLabs\DMarketLicensingKit\Order\OrderStatus` (snake_case,
// bukan lagi camelCase mock lama) — status datang langsung dari OrderRecord.status.

const STATE = {
    order: {
        submitted: 'neutral',
        accepted: 'warn',
        payment_reported: 'warn',
        payment_problem: 'danger',
        approved: 'success',
        delivered: 'success',
        rejected: 'stopped',
        expired: 'stopped',
        cancelled: 'stopped',
    },
};

const LABEL = {
    order: {
        submitted: '◔ Submitted',
        accepted: '◔ Accepted',
        payment_reported: '◔ PaymentReported',
        payment_problem: '⚠ PaymentProblem',
        approved: '✓ Approved',
        delivered: '✓ Delivered',
        rejected: '⊘ Rejected',
        expired: '○ Expired',
        cancelled: '⊘ Cancelled',
    },
};

export function statusState(domain, key) {
    return STATE[domain]?.[key] ?? 'neutral';
}

export function statusLabel(domain, key) {
    return LABEL[domain]?.[key] ?? key;
}
