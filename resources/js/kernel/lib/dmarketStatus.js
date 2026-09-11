// Peta status gabungan semua domain klaster DMarket → { state (utk
// <StatusText>/<StatusDot>), label (teks badge) }. Satu sumber kebenaran
// dikumpulkan dari salinan lib/status.js tiap plugin dmarket-* (order-approval,
// catalog, release-publishing, reseller-admin, governance, reseller) — dipisah
// per domain (key STATE/LABEL) persis pola aslinya, jadi tak ada tabrakan;
// domain `order` sendiri gabungan 2 sumber (order-approval sisi
// approved/cancelled, reseller sisi delivered/rejected) yang overlap di
// beberapa key dgn nilai identik, jadi aman disatukan.
//
// Plugin lama tak diubah di sini (lihat batch UI lanjutan) — tinggal ganti
// import lib/status.js lokal jadi file ini + domain yg relevan.

const STATE = {
    // Key snake_case = nilai WIRE sebenarnya (DLabs\DMarketLicensingKit\Order\
    // OrderStatus). Varian camelCase dipertahankan untuk pemanggil lama; tanpa
    // key snake_case, `payment_reported` jatuh ke fallback dan labelnya bocor
    // mentah ke layar (terjadi di plugin buyer & order-approval).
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
    // `product` = business status SIGNED (active|retired); key `active` (BUKAN
    // `verified`) supaya cocok backend ProductDefinition::STATUS_*. `productVerify`
    // = sumbu verify_status LOKAL terpisah (valid|quarantined).
    product: { draft: 'neutral', active: 'success', retired: 'stopped' },
    productVerify: { valid: 'success', quarantined: 'warn' },
    // `release`: verified/quarantined = sumbu verifikasi kriptografis lokal,
    // withdrawn = penarikan signed (PackageWithdrawal) yang menimpa keduanya.
    release: { draft: 'neutral', verified: 'success', quarantined: 'warn', withdrawn: 'danger' },
    reseller: { active: 'success', expired: 'stopped', revoked: 'danger' },
    proposal: { draft: 'neutral', collecting: 'warn', thresholdReached: 'success', applied: 'success' },
    // Seluruh nilai `LicenseDecision.status` yang mungkin. Sebelumnya `absent`,
    // `quarantined` dan keadaan trial tak ada di peta ini, jadi diam-diam jatuh
    // ke fallback 'neutral' — sebuah lisensi yang DIKARANTINA tampil sama
    // tenangnya dengan yang baik-baik saja.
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
        collecting: '◔ Mengumpulkan',
        thresholdReached: '◔ Threshold tercapai',
        applied: '✓ Applied',
    },
    license: {
        active: '● Aktif',
        trial: '◐ Masa coba',
        expired: '○ Kedaluwarsa',
        revoked: '⊘ Dicabut',
        absent: '○ Belum ada',
        quarantined: '⚠ Dikarantina',
        'trial-expired': '○ Masa coba habis',
        'trial-tampered': '⚠ Catatan masa coba tak cocok',
        'trial-tak-terverifikasi': '⚠ Identitas mesin tak terbaca',
    },
    topup: { pending: '◔ Pending', applied: '● Applied', void: '○ Void' },
};

export function statusState(domain, key) {
    return STATE[domain]?.[key] ?? 'neutral';
}

export function statusLabel(domain, key) {
    return LABEL[domain]?.[key] ?? key;
}
