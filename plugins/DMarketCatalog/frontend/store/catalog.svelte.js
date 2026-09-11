// store/catalog.svelte.js — DOMAIN MODEL DMarketCatalog (Svelte 5 runes).
// Tersambung ke DMarketCatalogController nyata (CatalogPublishService via
// app/Plugins/DMarketCatalog) — bukan lagi mutasi mock. `ProductDefinition`
// content-addressed & append-only (lihat App\Licensing\Catalog\ProductDefinition):
// TAK ADA "draft" server-side — draft di sini murni state lokal belum
// dikirim; Publish/Retire SELALU terbitkan objek signed BARU (catalog_version
// naik), bukan update in-place.

function categoryOf(productId) {
    if (productId === 'dlabsos-core') return 'core';
    if (productId?.startsWith('plugin:')) return 'plugin';
    if (productId?.startsWith('widget:')) return 'widget';

    return 'other';
}

function normalizeProduct(row) {
    return {
        id: row.product_id,
        name: row.display_name,
        description: row.description,
        kind: categoryOf(row.product_id),
        availableKinds: row.available_kinds ?? ['lifetime'],
        allowedTermsDays: row.allowed_terms_days ?? null,
        minKernel: row.min_kernel,
        maxKernel: row.max_kernel,
        termsVersion: row.terms_version,
        termsHash: row.terms_hash,
        status: row.status,
        verifyStatus: row.verify_status,
        catalogVersion: row.catalog_version,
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
        note: row.note,
        verifyStatus: row.verify_status,
        offerHash: row.content_hash,
    };
}

export function createCatalogStore({ toast, apiBase } = {}) {
    const emitToast = (message, variant = 'info') => toast?.({ message, variant });

    async function apiFetch(path, options = {}) {
        const res = await fetch(`${apiBase}${path}`, {
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            ...options,
        });
        const body = res.status === 204 ? null : await res.json().catch(() => null);
        if (!res.ok) {
            throw new Error(body?.message ?? `Request gagal (${res.status}).`);
        }
        return body;
    }

    let products = $state([]);
    let offers = $state([]);
    let drafts = $state([]); // belum ditandatangani/dikirim — cuma hidup di browser ini
    let signer = $state({ operational: { unlocked: false, unlocking: false, certId: '#OSC-07', passphrase: null } });

    async function loadProducts() {
        try {
            // Endpoint `index` mengirim products + offers sekaligus (1 round-trip).
            const data = await apiFetch('/products');
            products = (data.products ?? []).map(normalizeProduct);
            offers = (data.offers ?? []).map(normalizeOffer);
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    async function unlockSigner(kind, passphrase) {
        signer[kind].unlocking = true;
        signer[kind].passphrase = passphrase;
        signer[kind].unlocked = true;
        signer[kind].unlocking = false;
        emitToast('Signer operational unlocked.', 'success');
    }

    function lockSigner(kind) {
        signer[kind].unlocked = false;
        signer[kind].passphrase = null;
        emitToast('Signer operational dikunci kembali.', 'info');
    }

    function saveProductDraft(data) {
        const idx = drafts.findIndex((d) => d.id === data.id);
        if (idx >= 0) drafts[idx] = { ...drafts[idx], ...data };
        else drafts.push({ ...data, status: 'draft' });
        emitToast(`Draft "${data.name}" disimpan (lokal, belum ditandatangani).`, 'success');
    }

    function payloadFor(data, status, catalogVersion) {
        return {
            product_id: data.id,
            display_name: data.name,
            description: data.description,
            available_kinds: data.availableKinds,
            allowed_terms_days: data.availableKinds.includes('subscription') ? data.allowedTermsDays : null,
            min_kernel: data.minKernel || '0.0.0',
            max_kernel: data.maxKernel || null,
            terms_version: data.termsVersion,
            terms_hash: data.termsHash,
            status,
            catalog_version: catalogVersion,
            cert_id: signer.operational.certId,
            passphrase: signer.operational.passphrase,
        };
    }

    async function publishProduct(data) {
        if (!signer.operational.unlocked) {
            emitToast('Unlock signer operational dulu.', 'danger');

            return false;
        }

        const existing = products.find((p) => p.id === data.id);
        const catalogVersion = existing ? existing.catalogVersion + 1 : 1;

        try {
            await apiFetch('/products', { method: 'POST', body: JSON.stringify(payloadFor(data, 'active', catalogVersion)) });
            drafts = drafts.filter((d) => d.id !== data.id);
            await loadProducts();
            emitToast(`${data.name} dipublikasikan ke katalog.`, 'success');

            return true;
        } catch (e) {
            if (/passphrase/i.test(e.message)) lockSigner('operational');
            emitToast(e.message, 'danger');

            return false;
        }
    }

    async function retireProduct(productId) {
        const existing = products.find((p) => p.id === productId);
        if (!existing) return;
        if (!signer.operational.unlocked) {
            emitToast('Unlock signer operational dulu.', 'danger');

            return;
        }

        try {
            await apiFetch('/products', { method: 'POST', body: JSON.stringify(payloadFor(existing, 'retired', existing.catalogVersion + 1)) });
            await loadProducts();
            emitToast(`${existing.name} ditandai retired.`, 'success');
        } catch (e) {
            if (/passphrase/i.test(e.message)) lockSigner('operational');
            emitToast(e.message, 'danger');
        }
    }

    function offerPayloadFor(data) {
        return {
            offer_id: data.offerId,
            product_id: data.productId,
            kind: data.kind,
            term_days: data.kind === 'subscription' ? data.termDays : null,
            currency: data.currency,
            amount_minor: data.amountMinor,
            note: data.note || null,
            valid_days: data.validDays,
            cert_id: signer.operational.certId,
            passphrase: signer.operational.passphrase,
            // endpoint_id/encryption_pubkey binding di-resolve otomatis server-side
            // dari identitas P2P device ini. binding wajib non-kosong (required|array),
            // jadi kirim minimal binding_id.
            binding: { binding_id: globalThis.crypto?.randomUUID?.() ?? `bind-${Date.now()}` },
        };
    }

    async function publishOffer(data) {
        if (!signer.operational.unlocked) {
            emitToast('Unlock signer operational dulu.', 'danger');

            return false;
        }

        try {
            await apiFetch('/offers', { method: 'POST', body: JSON.stringify(offerPayloadFor(data)) });
            await loadProducts();
            emitToast(`Offer ${data.offerId} diterbitkan ke katalog.`, 'success');

            return true;
        } catch (e) {
            if (/passphrase/i.test(e.message)) lockSigner('operational');
            emitToast(e.message, 'danger');

            return false;
        }
    }

    return {
        get products() { return [...drafts, ...products]; },
        get offers() { return offers; },
        get signer() { return signer; },
        loadProducts,
        unlockSigner,
        lockSigner,
        saveProductDraft,
        publishProduct,
        publishOffer,
        retireProduct,
    };
}
