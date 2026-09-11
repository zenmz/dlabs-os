// store/governance.svelte.js — DOMAIN MODEL DMarketGovernance (Svelte 5 runes).
// State proposal/bootstrapStatus/activeCerts + action yang memutasinya —
// sudah tersambung ke RootBootstrapController/RootCeremonyController nyata
// (bukan mock). Root signing SENDIRI tetap CLI (`governance:root:sign-share`),
// store ini cuma draft/impor-signature/apply.

const PROPOSAL_TITLE = {
    'cert-issue': 'Terbitkan Cert (root-authored)',
    'cert-revoke': 'Revoke SignerCert',
    'cascade-revoke': 'Cascade-revoke',
};

export function createGovernanceStore({ toast, apiBase } = {}) {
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

    function deriveProposalStatus(p) {
        if (p.status === 'published') return 'applied';
        return (p.collected_signatures?.length ?? 0) >= p.threshold ? 'thresholdReached' : 'collecting';
    }

    function mapProposal(p) {
        return {
            id: p.request_id,
            kind: p.action,
            title: PROPOSAL_TITLE[p.action] ?? p.action,
            payload: p.unsigned_payload,
            threshold: p.threshold,
            totalCouncil: p.root_keys.length,
            payloadHash: p.event_hash,
            status: deriveProposalStatus(p),
            council: p.root_keys.map((k) => ({
                name: k.key_id,
                keyId: k.key_id,
                signed: (p.collected_signatures ?? []).some((s) => s.key_id === k.key_id),
            })),
        };
    }

    let proposals = $state([]);
    let bootstrapStatus = $state(null);
    let activeCerts = $state([]);

    const activeProposals = $derived(proposals.filter((p) => p.status !== 'applied'));

    async function loadProposals() {
        const data = await apiFetch('/root/proposals');
        proposals = data.proposals.map(mapProposal);
    }

    async function createProposal({ kind, payload }) {
        try {
            const created = await apiFetch('/root/proposals', {
                method: 'POST',
                body: JSON.stringify({ action: kind, payload }),
            });
            const proposal = mapProposal(created);
            proposals.push(proposal);
            emitToast(`Proposal ${proposal.id.slice(0, 8)}… diajukan — kumpulkan tanda tangan council.`, 'success');
            return proposal;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    async function importSignature(proposalId, entry) {
        try {
            const data = await apiFetch(`/root/proposals/${proposalId}/signatures`, {
                method: 'POST',
                body: JSON.stringify(entry),
            });
            const idx = proposals.findIndex((p) => p.id === proposalId);
            if (idx >= 0) proposals[idx] = mapProposal(data);
            if (!data.signature_accepted) {
                emitToast('Signature ditolak — key_id tak dikenal / payload hash tak cocok.', 'danger');
            } else {
                const collected = data.collected_signatures.length;
                emitToast(`Signature ${entry.key_id} diimpor (${collected}/${data.root_keys.length}).`, 'success');
            }
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    function thresholdReached(p) {
        return p.council.filter((m) => m.signed).length >= p.threshold;
    }

    async function applyProposal(proposalId) {
        try {
            const data = await apiFetch(`/root/proposals/${proposalId}/apply`, { method: 'POST' });
            const idx = proposals.findIndex((p) => p.id === proposalId);
            if (idx >= 0) proposals[idx] = mapProposal(data.proposal);
            emitToast(`Proposal diterapkan ke ledger governance well-known (event ${data.event_hash.slice(0, 10)}…).`, 'success');
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    async function cancelProposal(proposalId) {
        try {
            await apiFetch(`/root/proposals/${proposalId}`, { method: 'DELETE' });
            proposals = proposals.filter((p) => p.id !== proposalId);
            emitToast('Proposal draft dibatalkan.', 'info');
        } catch (e) {
            emitToast(e.message, 'danger');
        }
    }

    // Bootstrap root policy PROTOTIPE (RootBootstrapController) — sengaja
    // insecure, digerbang `insecure_mode_enabled` dari server. Lihat memory
    // project_native-desktop-ui-future-direction.
    async function loadBootstrapStatus() {
        bootstrapStatus = await apiFetch('/root/bootstrap');
    }

    // Cert aktif di ledger governance — sumber select cert_id di form Revoke.
    async function loadActiveCerts() {
        const data = await apiFetch('/root/certs');
        activeCerts = data.certs;
    }

    async function bootstrapRoot({ holders, threshold }) {
        try {
            const data = await apiFetch('/root/bootstrap', {
                method: 'POST',
                body: JSON.stringify({ holders, threshold }),
            });
            await loadBootstrapStatus();
            return data;
        } catch (e) {
            emitToast(e.message, 'danger');
            return null;
        }
    }

    return {
        get proposals() { return proposals; },
        get bootstrapStatus() { return bootstrapStatus; },
        get activeCerts() { return activeCerts; },
        get activeProposals() { return activeProposals; },

        loadProposals,
        loadBootstrapStatus,
        loadActiveCerts,
        bootstrapRoot,
        createProposal,
        importSignature,
        applyProposal,
        cancelProposal,
        thresholdReached,
    };
}
