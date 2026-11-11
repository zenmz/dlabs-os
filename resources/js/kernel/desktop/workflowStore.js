import { writable } from 'svelte/store';

const initialState = {
    workflows: [],
    activeWorkflow: null,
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
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
        }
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
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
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
