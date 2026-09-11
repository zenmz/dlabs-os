// Peta status domain → { state (utk <StatusText>/<StatusDot>), label (teks badge) }.
// Satu sumber kebenaran supaya tiap DataGrid/detail page konsisten. Pola sama
// dengan STATUS_LABEL+statusState() di resources/js/plugins/dwebenv/components/InstallerPanel.svelte.
//
// Domain katalog: `product`/`offer` (business + verify status). Plugin ini
// hanya urus katalog (dipecah dari dmarket-admin/lib/status.js).
//
// DUA SUMBU TERPISAH (jangan digabung, lihat StoredProductDefinition komentar):
// - `product` = business status SIGNED ProductDefinition (active|retired,
//   App\Licensing\Catalog\ProductDefinition::STATUS_*); `draft` cuma sisi klien
//   (belum ditandatangani/dikirim, lihat store/catalog.svelte.js).
// - `productVerify`/`offer` = verify_status LOKAL hasil ingest (valid|quarantined,
//   StoredProductDefinition/StoredVendorOffer::VERIFY_*) — quarantined = cert/binding
//   belum tiba (menunggu catch-up), bukan error → state `warn`.
const STATE = {
    product: { draft: 'neutral', active: 'success', retired: 'stopped' },
    productVerify: { valid: 'success', quarantined: 'warn' },
    offer: { valid: 'success', quarantined: 'warn' },
};

const LABEL = {
    product: { draft: '◇ Draft', active: '✓ Verified', retired: '○ Retired' },
    productVerify: { valid: '✓ Valid', quarantined: '⚠ Quarantined' },
    offer: { valid: '✓ Valid', quarantined: '⚠ Quarantined' },
};

export function statusState(domain, key) {
    return STATE[domain]?.[key] ?? 'neutral';
}

export function statusLabel(domain, key) {
    return LABEL[domain]?.[key] ?? key;
}
