// store/reseller-admin.svelte.js — DOMAIN MODEL DMarketResellerAdmin (Svelte 5
// runes). Tersambung ke DMarketResellerAdminController nyata
// (GovernanceIssuanceService — jalur yang sama dgn CLI reseller:topup /
// reseller:cascade-revoke), bukan lagi mutasi state lokal.
//
// Penerbitan ResellerCert BARU memang tak ada di sini: itu keputusan Root
// Council lewat root ceremony di plugin DMarket Governance.

function normalizeReseller(row) {
    return {
        certId: row.cert_id,
        // Cert cuma membawa HASH nama (privasi) — tak ada nama tampilan yang
        // bisa dipulihkan dari forest. Jangan mengarang label yang tak ada.
        displayNameHash: row.display_name_hash,
        pubkey: row.reseller_pubkey,
        scope: (row.product_scope ?? []).join(', '),
        allowedKinds: row.allowed_kinds ?? [],
        maxSubscriptionDays: row.max_subscription_days,
        notBefore: row.not_before,
        notAfter: row.not_after,
        baseQuota: row.base_quota,
        effectiveQuota: row.effective_quota,
        used: row.used,
        remaining: row.remaining,
        revoked: !!row.revoked,
        cascadeRevocations: row.cascade_revocations ?? [],
        topups: row.topups ?? [],
    };
}

/** Status turunan utk UI: cert dicabut vs kadaluarsa vs aktif. */
export function resellerState(row, nowSeconds = Math.floor(Date.now() / 1000)) {
    if (row.revoked) return 'revoked';
    if (row.notAfter && nowSeconds > row.notAfter) return 'expired';

    return 'active';
}

export function createResellerAdminStore({ toast, apiBase } = {}) {
    const emitToast = (message, variant = 'info') => toast?.({ message, variant });

    async function apiFetch(path, options = {}) {
        const res = await fetch(`${apiBase}${path}`, {
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            ...options,
        });
        const body = res.status === 204 ? null : await res.json().catch(() => null);
        if (!res.ok) {
            const error = new Error(body?.message ?? `Request gagal (${res.status}).`);
            error.status = res.status;
            throw error;
        }

        return body;
    }

    let resellers = $state([]);
    let reasons = $state([]);
    let loading = $state(false);
    // Passphrase hidup di memori tab ini saja — backend tak punya sesi signer,
    // tiap request menyertakannya (pola sama store katalog).
    let signer = $state({ operational: { unlocked: false, unlocking: false, certId: '', passphrase: null } });

    const activeResellers = $derived(resellers.filter((r) => resellerState(r) === 'active'));

    async function load() {
        loading = true;
        try {
            const data = await apiFetch('/resellers');
            resellers = (data.resellers ?? []).map(normalizeReseller);
            reasons = data.reasons ?? [];
        } catch (e) {
            emitToast(e.message, 'danger');
        } finally {
            loading = false;
        }
    }

    async function unlockSigner(kind, passphrase, certId) {
        signer[kind].unlocking = true;
        signer[kind].passphrase = passphrase;
        if (certId) signer[kind].certId = certId;
        signer[kind].unlocked = true;
        signer[kind].unlocking = false;
        emitToast('Signer operational unlocked (dipakai untuk request berikutnya).', 'success');
    }

    function lockSigner(kind) {
        signer[kind].unlocked = false;
        signer[kind].passphrase = null;
        emitToast('Signer operational dikunci kembali.', 'info');
    }

    function requireSigner() {
        if (!signer.operational.unlocked || !signer.operational.certId) {
            emitToast('Unlock signer operational dulu (isi cert_id admin + passphrase).', 'danger');

            return false;
        }

        return true;
    }

    function credentials() {
        return { cert_id: signer.operational.certId, passphrase: signer.operational.passphrase };
    }

    /**
     * `requestId` = idempotency key milik PERCOBAAN, dibuat komponen (bukan di sini).
     * Server men-default-kan kunci itu ke hash argumen tanpa unsur waktu, jadi tanpa
     * kunci eksplisit top-up kedua dgn jumlah+alasan sama diam-diam mengembalikan
     * event lama sambil melapor sukses. Komponen memakai ulang kunci yang sama saat
     * retry gagal, dan memperbaruinya sesudah sukses.
     */
    async function topupQuota(certId, additionalQuota, reasonCode, requestId = null) {
        if (!requireSigner()) return false;

        try {
            await apiFetch(`/resellers/${encodeURIComponent(certId)}/topup`, {
                method: 'POST',
                body: JSON.stringify({
                    additional_quota: Number(additionalQuota),
                    reason_code: reasonCode,
                    request_id: requestId,
                    ...credentials(),
                }),
            });
            await load();
            emitToast(`Top-up +${additionalQuota} untuk ${certId} diterbitkan ke ledger governance.`, 'success');

            return true;
        } catch (e) {
            if (/passphrase/i.test(e.message)) lockSigner('operational');
            emitToast(e.message, 'danger');

            return false;
        }
    }

    /** mode: none | from_issue_counter | all (mode `all` ditolak server — wajib root ceremony). */
    async function cascadeRevoke(certId, mode, { fromIssueCounter = null, productScope = null, reasonCode, requestId = null } = {}) {
        if (!requireSigner()) return false;

        try {
            await apiFetch(`/resellers/${encodeURIComponent(certId)}/cascade-revoke`, {
                method: 'POST',
                body: JSON.stringify({
                    mode,
                    from_issue_counter: fromIssueCounter,
                    product_scope: productScope,
                    reason_code: reasonCode,
                    request_id: requestId,
                    ...credentials(),
                }),
            });
            await load();
            emitToast(`Cascade-revoke (${mode}) untuk ${certId} diterbitkan.`, 'success');

            return true;
        } catch (e) {
            // 409 = mode=all: bukan kegagalan teknis, melainkan wewenang yang
            // memang ada di tempat lain. Arahkan, jangan suruh coba lagi.
            if (e.status === 409) {
                emitToast(`${e.message} Buka plugin "DMarket Governance" → Root Operations.`, 'warn');
            } else {
                if (/passphrase/i.test(e.message)) lockSigner('operational');
                emitToast(e.message, 'danger');
            }

            return false;
        }
    }

    return {
        get resellers() { return resellers; },
        get activeResellers() { return activeResellers; },
        get reasons() { return reasons; },
        get loading() { return loading; },
        get signer() { return signer; },
        load,
        unlockSigner,
        lockSigner,
        topupQuota,
        cascadeRevoke,
    };
}
