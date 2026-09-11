// lib/opsApi.js — cross-plugin fetch ke DMarketOps (BUKAN ctx.apiBase milik
// Governance sendiri, itu /api/plugins/dmarket-governance). Soft-dependency
// di level HTTP, pola sama ctx.openWindow lintas-plugin yang sudah dipakai
// dwebenv->dcode: kalau DMarketOps di-uninstall, panggilan ini gagal fetch
// dgn pesan jelas (caller wajib tangani), TIDAK ada coupling PHP/backend.
const BASE = '/api/plugins/dmarket-ops';

async function apiFetch(path, options = {}) {
    const res = await fetch(`${BASE}${path}`, {
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        ...options,
    });
    const body = res.status === 204 ? null : await res.json().catch(() => null);
    if (!res.ok) {
        throw new Error(body?.message ?? `Request ke DMarket Ops gagal (${res.status}).`);
    }
    return body;
}

export async function listOpsRequests() {
    const data = await apiFetch('/requests');
    return data.requests ?? [];
}

export async function issueOpsRequest(requestId, rootSigners) {
    return apiFetch(`/requests/${requestId}/issue`, {
        method: 'POST',
        body: JSON.stringify({ root_signers: rootSigners }),
    });
}
