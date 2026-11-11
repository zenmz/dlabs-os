import { writable } from 'svelte/store';

const initialState = {
    profile: null,
    peerAgents: [],
    loading: false,
    error: '',
};

const store = writable(initialState);

export const agentState = {
    subscribe: store.subscribe,

    async loadProfile() {
        try {
            const res = await fetch('/api/p2p/agent-profile', { headers: { Accept: 'application/json' } });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            store.update((s) => ({ ...s, profile: data }));
            return data;
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
        }
    },

    async updateProfile(profileData) {
        try {
            const res = await fetch('/api/p2p/agent-profile', {
                method: 'PUT',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                },
                body: JSON.stringify(profileData),
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            store.update((s) => ({ ...s, profile: data }));
            return data;
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
            throw e;
        }
    },

    async loadPeerAgents() {
        store.update((s) => ({ ...s, loading: true }));
        try {
            const res = await fetch('/api/p2p/peer-agents', { headers: { Accept: 'application/json' } });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            store.update((s) => ({ ...s, peerAgents: data || [], loading: false }));
            return data;
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
            return [];
        }
    },
};
