import { writable } from 'svelte/store';

const initialState = {
    workflows: [],
    activeWorkflow: null,
    artifacts: [],
    activePreview: null,
    summary: { total: 0, active: 0, completed: 0 },
    loading: false,
    error: '',
    isDialogOpen: false,
};

const store = writable(initialState);

export const workflowState = {
    subscribe: store.subscribe,

    async load() {
        store.update((s) => ({ ...s, loading: true, error: '' }));
        try {
            const res = await fetch('/api/workspace/workflows', {
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            store.update((s) => ({
                ...s,
                workflows: data.workflows || [],
                summary: data.summary || s.summary,
                loading: false,
            }));
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
        }
    },

    async openWorkflow(uuid) {
        store.update((s) => ({ ...s, loading: true, error: '', isDialogOpen: true }));
        try {
            const res = await fetch(`/api/workspace/workflows/${uuid}`, {
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            store.update((s) => ({
                ...s,
                activeWorkflow: data.workflow,
                loading: false,
                isDialogOpen: true,
            }));
            await this.fetchArtifacts(uuid);
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
        }
    },

    async fetchArtifacts(uuid) {
        try {
            const res = await fetch(`/api/workspace/workflows/${uuid}/artifacts`, {
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) return;
            const data = await res.json();
            store.update((s) => ({
                ...s,
                artifacts: data.artifacts || [],
            }));
        } catch (e) {
            console.warn('Failed to load workflow artifacts:', e);
        }
    },

    async attachArtifact(uuid, payload) {
        store.update((s) => ({ ...s, loading: true, error: '' }));
        try {
            const isFormData = payload instanceof FormData;
            const headers = { Accept: 'application/json' };
            if (!isFormData) {
                headers['Content-Type'] = 'application/json';
            }

            const res = await fetch(`/api/workspace/workflows/${uuid}/artifacts`, {
                method: 'POST',
                headers,
                body: isFormData ? payload : JSON.stringify(payload),
            });

            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            await this.fetchArtifacts(uuid);
            store.update((s) => ({ ...s, loading: false }));
            return data.artifact;
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
            throw e;
        }
    },

    async openPreview(artifact) {
        store.update((s) => ({ ...s, loading: true }));
        try {
            const res = await fetch(`/api/workspace/artifacts/${artifact.uuid}/preview`, {
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            store.update((s) => ({
                ...s,
                activePreview: data.preview,
                loading: false,
            }));
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
        }
    },

    closePreview() {
        store.update((s) => ({ ...s, activePreview: null }));
    },

    closeDialog() {
        store.update((s) => ({ ...s, isDialogOpen: false, activeWorkflow: null }));
    },

    async create(payload) {
        store.update((s) => ({ ...s, loading: true, error: '' }));
        try {
            const res = await fetch('/api/workspace/workflows', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                },
                body: JSON.stringify(payload),
            });
            const data = await res.json().catch(() => ({}));
            if (!res.ok) throw new Error(data.error || `HTTP ${res.status}`);
            await this.load();
            return data.workflow;
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
            throw e;
        }
    },

    async advance(uuid, payload) {
        store.update((s) => ({ ...s, loading: true, error: '' }));
        try {
            const res = await fetch(`/api/workspace/workflows/${uuid}/advance`, {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                },
                body: JSON.stringify(payload),
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            store.update((s) => ({
                ...s,
                activeWorkflow: data.workflow,
                loading: false,
            }));
            await this.load();
            return data.workflow;
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
            throw e;
        }
    },

    async togglePause(uuid, isPaused) {
        const action = isPaused ? 'resume' : 'pause';
        try {
            const res = await fetch(`/api/workspace/workflows/${uuid}/${action}`, {
                method: 'POST',
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            store.update((s) => ({
                ...s,
                activeWorkflow: data.workflow,
            }));
            await this.load();
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
        }
    },
};
