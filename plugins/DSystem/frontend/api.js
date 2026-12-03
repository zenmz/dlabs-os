import { tSync } from '@dlabsos/i18n';

async function request(apiBase, path, options = {}) {
    const res = await fetch(`${apiBase}${path}`, {
        headers: { 'Content-Type': 'application/json', Accept: 'application/json', ...(options.headers || {}) },
        ...options,
    });
    const data = await res.json().catch(() => null);
    if (!res.ok) {
        throw new Error(data?.message || tSync('errors.requestFailed', { status: res.status }, 'dsystem'));
    }
    return data;
}

export function createApi(apiBase) {
    return {
        getItems: () => request(apiBase, '/items'),

        inspect: async (file) => {
            const formData = new FormData();
            formData.append('package', file);
            const res = await fetch(`${apiBase}/inspect`, { method: 'POST', headers: { Accept: 'application/json' }, body: formData });
            const data = await res.json().catch(() => null);
            if (!res.ok) {
                throw new Error(data?.message || tSync('errors.inspectFailed', { status: res.status }, 'dsystem'));
            }
            return data;
        },

        install: async (file, consent = false, force = false) => {
            const formData = new FormData();
            formData.append('package', file);
            if (consent) formData.append('consent', 'true');
            if (force) formData.append('force', 'true');
            // no Content-Type: the browser fills in the multipart boundary
            const res = await fetch(`${apiBase}/install`, { method: 'POST', headers: { Accept: 'application/json' }, body: formData });
            const data = await res.json().catch(() => null);
            if (!res.ok) {
                throw new Error(data?.message || tSync('errors.installFailed', { status: res.status }, 'dsystem'));
            }
            return data;
        },

        uninstall: ({ type, slug, purge = false }) =>
            request(apiBase, '/uninstall', { method: 'POST', body: JSON.stringify({ type, slug, purge }) }),

        getUpdates: () => request(apiBase, '/updates'),

        getUpdateRepo: (name) => request(apiBase, `/updates/${encodeURIComponent(name)}/check`, { method: 'POST' }),

        setUpdateAuto: (auto) =>
            request(apiBase, '/updates/settings', { method: 'PUT', body: JSON.stringify({ auto }) }),

        applyUpdates: () => request(apiBase, '/updates/apply', { method: 'POST' }),

        getMcp: () => request(apiBase, '/mcp'),

        updateMcp: (payload) => request(apiBase, '/mcp', { method: 'PUT', body: JSON.stringify(payload) }),
    };
}
