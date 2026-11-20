import { tSync } from '@dlabsos/i18n';

const T = (key) => tSync(key, undefined, 'dmarket');

const STATE = {
    // snake_case keys are the real wire values (App\Commerce\Order\OrderStatus); camelCase kept for older callers
    order: {
        submitted: 'neutral',
        accepted: 'warn',
        payment_reported: 'warn',
        paymentReported: 'warn',
        payment_problem: 'danger',
        paymentProblem: 'danger',
        approved: 'success',
        delivered: 'success',
        rejected: 'stopped',
        expired: 'stopped',
        cancelled: 'stopped',
    },
    // `product` = signed business status (matches ProductDefinition::STATUS_*); `productVerify` = separate local verify_status axis
    product: { draft: 'neutral', active: 'success', retired: 'stopped' },
    productVerify: { valid: 'success', quarantined: 'warn' },
    // `release`: verified/quarantined = local cryptographic axis; withdrawn (signed PackageWithdrawal) overrides both
    release: { draft: 'neutral', verified: 'success', quarantined: 'warn', withdrawn: 'danger' },
    reseller: { active: 'success', expired: 'stopped', revoked: 'danger' },
    proposal: { draft: 'neutral', collecting: 'warn', thresholdReached: 'success', applied: 'success' },
    // every possible `LicenseDecision.status`; a missing key falls back to 'neutral' and would make quarantined look healthy
    license: {
        active: 'success',
        trial: 'warn',
        expired: 'stopped',
        revoked: 'danger',
        absent: 'neutral',
        quarantined: 'warn',
        'trial-expired': 'stopped',
        'trial-tampered': 'danger',
        'trial-tak-terverifikasi': 'danger',
    },
    topup: { pending: 'warn', applied: 'success', void: 'stopped' },
};

const LABEL = {
    order: {
        submitted: '◔ Submitted',
        accepted: '◔ Accepted',
        payment_reported: '◔ PaymentReported',
        paymentReported: '◔ PaymentReported',
        payment_problem: '⚠ PaymentProblem',
        paymentProblem: '⚠ PaymentProblem',
        approved: '✓ Approved',
        delivered: '✓ Delivered',
        rejected: '⊘ Rejected',
        expired: '○ Expired',
        cancelled: '⊘ Cancelled',
    },
    product: { draft: '◇ Draft', active: '✓ Verified', retired: '○ Retired' },
    productVerify: { valid: '✓ Valid', quarantined: '⚠ Quarantined' },
    release: { draft: '◇ Draft', verified: '✓ Verified', quarantined: '⚠ Quarantined', withdrawn: '⊘ Withdrawn' },
    reseller: { active: '● Active', expired: '○ Expired', revoked: '⊘ Revoked' },
    proposal: {
        draft: '◇ Draft proposal',
        get collecting() { return T('status.proposal.collecting'); },
        get thresholdReached() { return T('status.proposal.thresholdReached'); },
        applied: '✓ Applied',
    },
    license: {
        get active() { return T('status.license.active'); },
        get trial() { return T('status.license.trial'); },
        get expired() { return T('status.license.expired'); },
        get revoked() { return T('status.license.revoked'); },
        get absent() { return T('status.license.absent'); },
        get quarantined() { return T('status.license.quarantined'); },
        get 'trial-expired'() { return T('status.license.trialExpired'); },
        get 'trial-tampered'() { return T('status.license.trialTampered'); },
        get 'trial-tak-terverifikasi'() { return T('status.license.trialUnverified'); },
    },
    topup: { pending: '◔ Pending', applied: '● Applied', void: '○ Void' },
};

export function statusState(domain, key) {
    return STATE[domain]?.[key] ?? 'neutral';
}

export function statusLabel(domain, key) {
    return LABEL[domain]?.[key] ?? key;
}
