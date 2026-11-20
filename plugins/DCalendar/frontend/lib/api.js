import { translateApiError } from '@dlabsos/kernel/lib/apiError.js';

// Laravel validation errors carry per-field messages; the first one is the most useful toast text.
function errorText(data) {
    const fields = data?.errors ? Object.values(data.errors).flat() : [];
    return fields[0] ?? translateApiError(data);
}

async function request(apiBase, path, options = {}) {
    const res = await fetch(`${apiBase}${path}`, {
        ...options,
        headers: { 'Content-Type': 'application/json', Accept: 'application/json', ...(options.headers || {}) },
    });
    const data = await res.json().catch(() => null);
    if (!res.ok) {
        const err = new Error(errorText(data));
        err.fields = data?.errors ?? {};
        throw err;
    }
    return data;
}

export function createApi(apiBase) {
    return {
        occurrences: (from, to) => request(apiBase, `/events?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}`).then((d) => d.occurrences),
        create: (payload) => request(apiBase, '/events', { method: 'POST', body: JSON.stringify(payload) }),
        update: (id, payload) => request(apiBase, `/events/${id}`, { method: 'PUT', body: JSON.stringify(payload) }),
        remove: (id, scope, originalStart) => request(apiBase, `/events/${id}`, { method: 'DELETE', body: JSON.stringify({ scope, original_start: originalStart }) }),
        projects: () => request(apiBase, '/projects').then((d) => d.projects),
        proposals: () => request(apiBase, '/proposals').then((d) => d.proposals),
        acceptProposal: (id, index, share) => request(apiBase, `/proposals/${id}/accept`, { method: 'POST', body: JSON.stringify({ index, share }) }),
        declineProposal: (id) => request(apiBase, `/proposals/${id}/reject`, { method: 'POST', body: '{}' }),
        preferences: () => request(apiBase, '/preferences').then((d) => d.preferences),
        savePreferences: (patch) => request(apiBase, '/preferences', { method: 'PUT', body: JSON.stringify(patch) }).then((d) => d.preferences),
    };
}
