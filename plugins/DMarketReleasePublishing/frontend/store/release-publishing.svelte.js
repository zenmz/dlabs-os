// store/release-publishing.svelte.js — DOMAIN MODEL DMarketReleasePublishing
// (Svelte 5 runes). Tersambung ke DMarketReleasePublishingController nyata
// (ReleasePublishService via app/Plugins/DMarketReleasePublishing) — bukan lagi
// mutasi mock.
//
// TIDAK ADA "draft" di sini (beda dari store katalog yang punya draft lokal):
// sebuah release tak punya arti sebelum bytes artifact-nya nyata dan
// ditandatangani release signer — menyimpan draft cuma akan memancing ilusi
// "sudah ada release" padahal tak ada yang bisa dipasang siapa pun. Perbaikan
// release = release_id baru; penarikan = PackageWithdrawal (append-only,
// 40-package-delivery.md).

function normalizeRelease(row) {
    return {
        id: row.release_id,
        productId: row.product_id,
        version: row.version,
        platform: row.platform,
        artifactHash: row.artifact_hash,
        artifactSize: row.artifact_size,
        artifactFormat: row.artifact_format,
        minKernel: row.compatibility?.min_kernel ?? null,
        maxKernel: row.compatibility?.max_kernel ?? null,
        manifestHash: row.manifest_hash,
        sourceProtection: row.source_protection,
        certId: row.release_signer_cert_id,
        issuedAt: row.issued_at,
        contentHash: row.content_hash,
        verifyStatus: row.verify_status,
        missingRefs: row.missing_refs ?? null,
        withdrawn: !!row.withdrawn,
    };
}

export function formatSize(bytes) {
    if (!Number.isFinite(bytes)) return '—';
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;

    return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/** Status turunan utk UI — gabungan verify_status kriptografis + penarikan. */
export function releaseState(release) {
    if (release.withdrawn) return 'withdrawn';

    return release.verifyStatus === 'valid' ? 'verified' : 'quarantined';
}

export function createReleasePublishingStore({ toast, apiBase } = {}) {
    const emitToast = (message, variant = 'info') => toast?.({ message, variant });

    async function apiFetch(path, options = {}) {
        const res = await fetch(`${apiBase}${path}`, { headers: { Accept: 'application/json' }, ...options });
        const body = res.status === 204 ? null : await res.json().catch(() => null);
        if (!res.ok) {
            throw new Error(body?.message ?? `Request gagal (${res.status}).`);
        }

        return body;
    }

    async function apiJson(path, payload) {
        return apiFetch(path, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify(payload),
        });
    }

    let releases = $state([]);
    let products = $state([]);
    let summary = $state({ releases_valid: 0, releases_quarantined: 0, withdrawals_valid: 0 });
    let loading = $state(false);
    // Passphrase disimpan di memori tab ini saja (pola sama store katalog):
    // backend tak punya sesi signer, tiap request menyertakan passphrase-nya.
    let signer = $state({ release: { unlocked: false, unlocking: false, certId: '', passphrase: null } });

    async function load() {
        loading = true;
        try {
            const [list, status] = await Promise.all([apiFetch('/releases'), apiFetch('/status')]);
            releases = (list.releases ?? []).map(normalizeRelease);
            products = status.products ?? [];
            summary = status;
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
        emitToast('Signer release unlocked (dipakai untuk request berikutnya).', 'success');
    }

    function lockSigner(kind) {
        signer[kind].unlocked = false;
        signer[kind].passphrase = null;
        emitToast('Signer release dikunci kembali.', 'info');
    }

    function requireSigner() {
        if (!signer.release.unlocked || !signer.release.certId) {
            emitToast('Unlock signer release dulu (isi cert_id + passphrase).', 'danger');

            return false;
        }

        return true;
    }

    /** Buat key release signer baru — pubkey hasilnya dipakai saat mengajukan cert. */
    async function generateKey(certId, passphrase) {
        try {
            const res = await apiJson('/keys', { cert_id: certId, passphrase });
            emitToast(`Key release signer dibuat. holder_pubkey: ${res.holder_pubkey}`, 'success');

            return res;
        } catch (e) {
            emitToast(e.message, 'danger');

            return null;
        }
    }

    /**
     * Ajukan ReleaseSignerCert ke antrean DMarket Ops — satu langkah: server
     * yang menyiapkan key (unlock-or-generate) lalu mengantre pengajuannya.
     */
    async function requestCert(payload) {
        try {
            const res = await apiJson('/certs', payload);
            emitToast(res.message ?? 'Cert diajukan ke antrean DMarket Ops.', 'success');

            return res;
        } catch (e) {
            emitToast(e.message, 'danger');

            return null;
        }
    }

    /**
     * @param {{file: File, productId: string, version: string, platform: string,
     *   artifactFormat: string, minKernel: string, maxKernel: string,
     *   sourceProtection: string, releaseId?: string}} data
     */
    async function publishRelease(data) {
        if (!requireSigner()) return false;

        const form = new FormData();
        form.append('artifact', data.file);
        form.append('product_id', data.productId);
        form.append('version', data.version);
        form.append('platform', data.platform);
        form.append('artifact_format', data.artifactFormat);
        form.append('source_protection', data.sourceProtection);
        if (data.releaseId) form.append('release_id', data.releaseId);
        if (data.minKernel) form.append('min_kernel', data.minKernel);
        if (data.maxKernel) form.append('max_kernel', data.maxKernel);
        form.append('cert_id', signer.release.certId);
        form.append('passphrase', signer.release.passphrase);

        try {
            const res = await apiFetch('/releases', { method: 'POST', body: form });
            await load();
            emitToast(`Release ${res.product_id} v${res.version} ditandatangani & disebarkan.`, 'success');

            return true;
        } catch (e) {
            if (/passphrase/i.test(e.message)) lockSigner('release');
            emitToast(e.message, 'danger');

            return false;
        }
    }

    async function withdrawRelease(releaseId, reasonCode) {
        if (!requireSigner()) return false;

        try {
            await apiJson(`/releases/${encodeURIComponent(releaseId)}/withdraw`, {
                reason_code: reasonCode,
                cert_id: signer.release.certId,
                passphrase: signer.release.passphrase,
            });
            await load();
            emitToast(`Release ${releaseId} ditarik (PackageWithdrawal diterbitkan).`, 'success');

            return true;
        } catch (e) {
            if (/passphrase/i.test(e.message)) lockSigner('release');
            emitToast(e.message, 'danger');

            return false;
        }
    }

    return {
        get releases() { return releases; },
        get products() { return products; },
        get summary() { return summary; },
        get loading() { return loading; },
        get signer() { return signer; },
        load,
        unlockSigner,
        lockSigner,
        generateKey,
        requestCert,
        publishRelease,
        withdrawRelease,
    };
}
