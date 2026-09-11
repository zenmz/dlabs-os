// store/reseller.svelte.js — DOMAIN MODEL DMarketReseller (Svelte 5 runes).
// Tersambung ke DMarketResellerController nyata (OrderService /
// LicenseIssuanceService / CatalogPublishService — service yang PERSIS SAMA
// dipakai jalur admin).
//
// Model kuota: ResellerCert punya SATU `base_quota`, ditambah QuotaTopup, dan
// dikonsumsi `issue_counter` yang naik 1 tiap penerbitan lisensi — apa pun
// produknya (lihat App\Licensing\Verifier\QuotaVerifier). Pembatasan per
// produk dilakukan lewat `product_scope`, bukan lewat jatah terpisah per produk.

function normalizeOrder(row) {
    const request = row.request_json ?? {};

    return {
        id: row.order_id,
        status: row.status,
        productId: request.requested_product_id,
        kind: request.requested_kind,
        termDays: request.requested_term_days,
        offerHash: request.offer_hash,
        buyerNode: request.buyer_reply_address?.endpoint_id,
        acceptedJson: row.accepted_json,
        paymentJson: row.payment_reported_json,
        licenseId: row.license_id,
        updatedAt: row.updated_at,
    };
}

function normalizeOffer(row) {
    return {
        id: row.offer_id,
        productId: row.product_id,
        kind: row.kind,
        termDays: row.term_days,
        currency: row.currency,
        amountMinor: row.amount_minor,
        validUntil: row.valid_until,
        verifyStatus: row.verify_status,
        offerHash: row.content_hash,
    };
}

function normalizeLicense(row) {
    return {
        id: row.license_id,
        productId: row.product_id,
        kind: row.kind,
        buyerNode: row.node_pubkey,
        issuedAt: row.issued_at,
        expiry: row.effective_expiry,
        revoked: !!row.revoked,
        reasonCode: row.reason_code,
    };
}

/** Status turunan lisensi utk UI — dicabut menang atas kadaluarsa. */
export function licenseState(license, nowSeconds = Math.floor(Date.now() / 1000)) {
    if (license.revoked) return 'revoked';
    if (license.expiry && nowSeconds > license.expiry) return 'expired';

    return 'active';
}

export function formatDate(unix) {
    return unix ? new Date(unix * 1000).toISOString().slice(0, 10) : '—';
}

export function createResellerStore({ toast, apiBase } = {}) {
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

    function post(path, payload) {
        return apiFetch(path, { method: 'POST', body: JSON.stringify(payload) });
    }

    let cert = $state(null);
    let availableCerts = $state([]);
    let products = $state([]);
    let orders = $state([]);
    let offers = $state([]);
    let licenses = $state([]);
    let loading = $state(false);
    // Identitas aktif + passphrase hidup di memori tab ini saja (backend tak
    // punya sesi signer; tiap request menyertakannya).
    let signer = $state({ unlocked: false, unlocking: false, certId: '', passphrase: null });

    const pendingOrders = $derived(orders.filter((o) => ['submitted', 'accepted', 'payment_reported'].includes(o.status)));
    const activeLicenses = $derived(licenses.filter((l) => licenseState(l) === 'active'));
    const quotaRemaining = $derived(cert ? cert.remaining : 0);

    async function loadStatus() {
        const query = signer.certId ? `?cert_id=${encodeURIComponent(signer.certId)}` : '';
        const data = await apiFetch(`/status${query}`);
        availableCerts = data.available_certs ?? [];
        cert = data.cert;
        products = data.products ?? [];
        // Kalau operator belum memilih cert, ikuti yang server pilih (cert
        // pertama yang key-nya ada di mesin ini) supaya UI tak kosong sia-sia.
        if (!signer.certId && cert) signer.certId = cert.cert_id;
    }

    async function load() {
        loading = true;
        try {
            await loadStatus();
            const [orderData, offerData] = await Promise.all([
                apiFetch('/orders'),
                apiFetch(signer.certId ? `/offers?cert_id=${encodeURIComponent(signer.certId)}` : '/offers'),
            ]);
            orders = (orderData.orders ?? []).map(normalizeOrder);
            offers = (offerData.offers ?? []).map(normalizeOffer);
            licenses = signer.certId ? await loadLicenses() : [];
        } catch (e) {
            emitToast(e.message, 'danger');
        } finally {
            loading = false;
        }
    }

    async function loadLicenses() {
        try {
            const data = await apiFetch(`/licenses?cert_id=${encodeURIComponent(signer.certId)}`);

            return (data.licenses ?? []).map(normalizeLicense);
        } catch (e) {
            // 404 = cert belum dikenal forest lokal; bukan error yang perlu
            // diteriakkan tiap kali halaman dibuka.
            if (e.status !== 404) emitToast(e.message, 'danger');

            return [];
        }
    }

    async function unlockSigner(passphrase, certId) {
        signer.unlocking = true;
        signer.passphrase = passphrase;
        if (certId) signer.certId = certId;
        signer.unlocked = true;
        signer.unlocking = false;
        emitToast('Signer reseller unlocked (dipakai untuk request berikutnya).', 'success');
        await load();
    }

    function lockSigner() {
        signer.unlocked = false;
        signer.passphrase = null;
        emitToast('Signer reseller dikunci kembali.', 'info');
    }

    function requireSigner() {
        if (!signer.unlocked || !signer.certId) {
            emitToast('Unlock signer reseller dulu (isi cert_id + passphrase).', 'danger');

            return false;
        }

        return true;
    }

    function credentials() {
        return { cert_id: signer.certId, passphrase: signer.passphrase };
    }

    async function run(action, fn, successMessage) {
        if (!requireSigner()) return false;

        try {
            const result = await fn();
            await load();
            emitToast(typeof successMessage === 'function' ? successMessage(result) : successMessage, 'success');

            return true;
        } catch (e) {
            if (/passphrase/i.test(e.message)) lockSigner();
            emitToast(e.message, 'danger');

            return false;
        }
    }

    /** Buat key reseller baru; pubkey hasilnya dipakai saat mengajukan ResellerCert. */
    async function generateKey(certId, passphrase) {
        try {
            const res = await post('/keys', { cert_id: certId, passphrase });
            emitToast(`Key dibuat. holder_pubkey: ${res.holder_pubkey}`, 'success');

            return res;
        } catch (e) {
            emitToast(e.message, 'danger');

            return null;
        }
    }

    /**
     * Ajukan ResellerCert ke antrean DMarket Ops — satu langkah: server yang
     * menyiapkan key (unlock-or-generate) lalu mengantre pengajuannya, jadi
     * pubkey tak perlu disalin manual ke panel lain.
     */
    async function requestCert(payload) {
        try {
            const res = await post('/certs', payload);
            emitToast(res.message ?? 'Cert diajukan ke antrean DMarket Ops.', 'success');

            return res;
        } catch (e) {
            emitToast(e.message, 'danger');

            return null;
        }
    }

    function publishOffer(data) {
        return run('offer', () => post('/offers', {
            offer_id: data.offerId || null,
            product_id: data.productId,
            kind: data.kind,
            term_days: data.kind === 'subscription' ? Number(data.termDays) : null,
            currency: data.currency,
            amount_minor: Number(data.amountMinor),
            note: data.note || null,
            valid_days: data.validDays ? Number(data.validDays) : null,
            ...credentials(),
        }), `Offer ${data.productId} diterbitkan ke katalog.`);
    }

    function acceptOrder(id, { amountMinor, currency, instructions, deadlineDays }) {
        return run('accept', () => post(`/orders/${encodeURIComponent(id)}/accept`, {
            amount_minor: Number(amountMinor),
            currency,
            payment_instructions: instructions,
            deadline_days: deadlineDays ? Number(deadlineDays) : null,
            ...credentials(),
        }), `Instruksi bayar dikirim ke buyer untuk ${id}.`);
    }

    /** Reject tak butuh signature baru (transisi lokal) — tak memerlukan signer unlocked. */
    async function rejectOrder(id, reasonCode = 'rejected-by-reseller') {
        try {
            await post(`/orders/${encodeURIComponent(id)}/reject`, { reason_code: reasonCode });
            await load();
            emitToast(`${id} ditolak.`, 'info');

            return true;
        } catch (e) {
            emitToast(e.message, 'danger');

            return false;
        }
    }

    /** Hangus: jalan keluar dari `accepted` yang buyer-nya tak pernah membayar (server menolak sebelum tenggat). */
    async function expireOrder(id, reasonCode = 'payment-deadline-passed') {
        try {
            await post(`/orders/${encodeURIComponent(id)}/expire`, { reason_code: reasonCode });
            await load();
            emitToast(`${id} ditandai hangus.`, 'info');

            return true;
        } catch (e) {
            emitToast(e.message, 'danger');

            return false;
        }
    }

    function approveOrder(id) {
        return run('approve', () => post(`/orders/${encodeURIComponent(id)}/approve`, credentials()),
            `Lisensi untuk ${id} diterbitkan & dikirim ke buyer.`);
    }

    function renewLicense(id, additionalTermDays) {
        return run('renew', () => post(`/licenses/${encodeURIComponent(id)}/renew`, {
            additional_term_days: Number(additionalTermDays),
            ...credentials(),
        }), `Lisensi ${id} diperpanjang ${additionalTermDays} hari.`);
    }

    function revokeLicense(id, reasonCode) {
        return run('revoke', () => post(`/licenses/${encodeURIComponent(id)}/revoke`, {
            reason_code: reasonCode,
            ...credentials(),
        }), `Lisensi ${id} dicabut (${reasonCode}).`);
    }

    function migrateLicense(id, newNodePubkey, reasonCode) {
        return run('migrate', () => post(`/licenses/${encodeURIComponent(id)}/migrate`, {
            new_node_pubkey: newNodePubkey,
            reason_code: reasonCode,
            ...credentials(),
        }), `Lisensi ${id} dipindah ke ${newNodePubkey}.`);
    }

    async function selectCert(certId) {
        signer.certId = certId;
        // Cert berganti = identitas berganti; passphrase lama tak berlaku.
        signer.unlocked = false;
        signer.passphrase = null;
        await load();
    }

    return {
        get cert() { return cert; },
        get availableCerts() { return availableCerts; },
        get products() { return products; },
        get orders() { return orders; },
        get offers() { return offers; },
        get licenses() { return licenses; },
        get loading() { return loading; },
        get signer() { return signer; },
        get pendingOrders() { return pendingOrders; },
        get activeLicenses() { return activeLicenses; },
        get quotaRemaining() { return quotaRemaining; },

        load,
        selectCert,
        unlockSigner,
        lockSigner,
        generateKey,
        requestCert,
        publishOffer,
        acceptOrder,
        rejectOrder,
        expireOrder,
        approveOrder,
        renewLicense,
        revokeLicense,
        migrateLicense,
    };
}
