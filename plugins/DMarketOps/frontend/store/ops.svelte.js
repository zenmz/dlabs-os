// store/ops.svelte.js — DOMAIN MODEL DMarketOps (Svelte 5 runes). Tersambung
// ke DMarketOpsController nyata (bukan mock) — requests/create/delete. Tak
// ada issueRequest di sini — menandatangani/menerbitkan itu wewenang Root
// Council, dilakukan dari DMarket Governance > Antrean Ops (cross-plugin
// fetch sendiri di sana, lihat lib/opsApi.js plugin itu).

export function createOpsStore({ toast, apiBase } = {}) {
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

    let requests = $state([]);
    // cert_types & license_kinds datang dari server (enum tertutup di
    // `CertFieldSpec`) — jangan dihardcode di sini, dua daftar yang bisa
    // berbeda diam-diam lebih buruk daripada satu request tambahan.
    let status = $state({
        bootstrapped: null,
        insecure_mode_enabled: false,
        capabilities: [],
        cert_types: ['operational-signer'],
        license_kinds: ['lifetime', 'subscription'],
    });

    async function loadRequests() {
        const data = await apiFetch('/requests');
        requests = data.requests ?? [];
    }

    async function loadStatus() {
        try {
            status = await apiFetch('/status');
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    async function createRequest(payload) {
        try {
            const created = await apiFetch('/requests', { method: 'POST', body: JSON.stringify(payload) });
            requests = [created, ...requests];
            return created;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    async function deleteRequest(requestId) {
        try {
            await apiFetch(`/requests/${requestId}`, { method: 'DELETE' });
            requests = requests.filter((r) => r.request_id !== requestId);
            return true;
        } catch (e) {
            emitToast(e.message, 'danger');
            return false;
        }
    }

    return {
        get requests() { return requests; },
        get status() { return status; },
        loadRequests,
        loadStatus,
        createRequest,
        deleteRequest,
    };
}
