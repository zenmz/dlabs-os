import { translateApiError } from '@dlabsos/kernel/lib/apiError.js';

async function request(apiBase, path, options = {}) {
    const res = await fetch(`${apiBase}${path}`, {
        headers: { 'Content-Type': 'application/json', Accept: 'application/json', ...(options.headers || {}) },
        ...options,
    });
    const data = await res.json().catch(() => null);
    if (!res.ok) {
        // Kontrak {message,key,params} (ADR-029): key+params diterjemahkan ulang di sini
        // supaya locale klien menang atas locale server saat request diproses.
        throw new Error(translateApiError(data));
    }
    return data;
}

export function createApi(apiBase) {
    return {
        self: () => request(apiBase, '/self'),

        packages: () => request(apiBase, '/packages'),
        offer: (payload) => request(apiBase, '/offers', { method: 'POST', body: JSON.stringify(payload) }),

        job: (jobId) => request(apiBase, `/jobs/${jobId}`),
        jobs: (params = '') => request(apiBase, `/jobs${params}`),
        accept: (jobId) => request(apiBase, `/jobs/${jobId}/accept`, { method: 'POST', body: '{}' }),
        decline: (jobId, reason) =>
            request(apiBase, `/jobs/${jobId}/decline`, { method: 'POST', body: JSON.stringify({ reason }) }),

        autoSenders: () => request(apiBase, '/auto-senders'),
        allowAutoSender: (payload) => request(apiBase, '/auto-senders', { method: 'POST', body: JSON.stringify(payload) }),
        revokeAutoSender: (endpointId) => request(apiBase, `/auto-senders/${endpointId}`, { method: 'DELETE' }),

        groups: () => request(apiBase, '/groups'),
        saveGroup: (topic, payload) => request(apiBase, `/groups/${topic}`, { method: 'PUT', body: JSON.stringify(payload) }),
        deleteGroup: (topic) => request(apiBase, `/groups/${topic}`, { method: 'DELETE' }),
    };
}
