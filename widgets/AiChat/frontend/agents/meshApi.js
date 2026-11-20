// Core agent-mesh API is a platform endpoint, not this widget's backend, so it is not under ctx.apiBase.
const MESH = '/api/agent-mesh';

async function call(url, { method = 'GET', body } = {}) {
    const res = await fetch(url, {
        method,
        headers: { Accept: 'application/json', ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}) },
        body: body !== undefined ? JSON.stringify(body) : undefined,
    });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) {
        const error = new Error(data.message || `HTTP ${res.status}`);
        error.status = res.status;
        throw error;
    }
    return data;
}

export function createMeshApi(apiBase) {
    return {
        queue: () => call(`${MESH}/queue`).then((d) => d.items ?? []),
        approve: (item) => call(`${MESH}/queue/${encodeURIComponent(item.corr_id)}/approve`, { method: 'POST', body: { sender: item.sender } }),
        reject: (item) => call(`${MESH}/queue/${encodeURIComponent(item.corr_id)}/reject`, { method: 'POST', body: { sender: item.sender } }),
        proposals: () => call(`${apiBase}/agent/confirmations`).then((d) => d.confirmations ?? []),
        approveProposal: (id) => call(`${apiBase}/agent/confirmations/${encodeURIComponent(id)}/approve`, { method: 'POST' }),
        rejectProposal: (id) => call(`${apiBase}/agent/confirmations/${encodeURIComponent(id)}/reject`, { method: 'POST' }),
        requests: () => call(`${MESH}/requests`).then((d) => d.items ?? []),
        audit: (filters = {}) => {
            const q = new URLSearchParams(Object.entries(filters).filter(([, v]) => v));
            return call(`${MESH}/audit?${q}`).then((d) => d.items ?? []);
        },
        deny: (endpointId, deny) => call(`${MESH}/overrides/${encodeURIComponent(endpointId)}`, { method: 'PUT', body: { deny } }),
        threads: () => call(`${MESH}/threads`).then((d) => d.items ?? []),
        thread: (id) => call(`${MESH}/threads/${id}`),
        stopThread: (id) => call(`${MESH}/threads/${id}/stop`, { method: 'POST' }),
        repos: () => call(`${MESH}/repo-bindings`).then((d) => d.items ?? []),
        bindRepo: (projectRef, path) => call(`${MESH}/repo-bindings`, { method: 'PUT', body: { project_ref: projectRef, path } }),
        unbindRepo: (projectRef) => call(`${MESH}/repo-bindings`, { method: 'DELETE', body: { project_ref: projectRef } }),
        presence: () => call(`${MESH}/presence`),
        setPresence: (status) => call(`${MESH}/presence`, { method: 'PUT', body: { status } }),
    };
}

/** endpoint_id → display name from the P2P contacts, falling back to a short id. */
export async function contactNames(p2p) {
    let list = [];
    try {
        list = (await p2p?.contacts?.list?.()) ?? [];
    } catch {
        list = [];
    }
    const names = {};
    for (const c of Array.isArray(list) ? list : []) {
        if (c?.endpoint_id) names[c.endpoint_id] = c.local_name || c.nickname || '';
    }
    return names;
}

export function shortId(id) {
    return typeof id === 'string' && id.length > 12 ? `${id.slice(0, 6)}…${id.slice(-4)}` : (id ?? '');
}

export function personLabel(names, id) {
    return names[id] || shortId(id);
}

/** Peer text for display: the answer text or summary, never rendered as HTML. */
export function peerText(result) {
    if (!result || typeof result !== 'object') return '';
    return typeof result.text === 'string' && result.text !== '' ? result.text : (typeof result.summary === 'string' ? result.summary : '');
}
