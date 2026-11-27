import { writable } from 'svelte/store';

const initialState = {
    status: {
        is_founder: false,
        ca_pubkey: null,
        has_member_cert: false,
        member_endpoint_id: null,
        trusted_ca_pubkeys: [],
    },
    diagnostics: null,
    loading: false,
    error: '',
};

const store = writable(initialState);

export const caState = {
    subscribe: store.subscribe,

    async loadStatus() {
        store.update((s) => ({ ...s, loading: true, error: '' }));
        try {
            const res = await fetch('/api/p2p/ca/status', { headers: { Accept: 'application/json' } });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            store.update((s) => ({ ...s, status: data, loading: false }));
            return data;
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
            throw e;
        }
    },

    async addTrustedCa(caPubkey) {
        try {
            const res = await fetch('/api/p2p/ca/trust', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                },
                body: JSON.stringify({ ca_pubkey: caPubkey.trim() }),
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            await this.loadStatus();
            return true;
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
            throw e;
        }
    },

    async removeTrustedCa(caPubkey) {
        try {
            const res = await fetch(`/api/p2p/ca/trust/${encodeURIComponent(caPubkey.trim())}`, {
                method: 'DELETE',
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            await this.loadStatus();
            return true;
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
            throw e;
        }
    },

    async issueCert(memberEndpointId) {
        try {
            const res = await fetch('/api/p2p/ca/issue', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                },
                body: JSON.stringify({ member_endpoint_id: memberEndpointId.trim() }),
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            await this.loadStatus();
            return data.cert;
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
            throw e;
        }
    },

    async importCert(cert) {
        try {
            const res = await fetch('/api/p2p/ca/import-cert', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                },
                body: JSON.stringify({ cert }),
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            await this.loadStatus();
            return true;
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
            throw e;
        }
    },

    async loadDiagnostics() {
        try {
            const res = await fetch('/api/p2p/mailbox/diagnostics', { headers: { Accept: 'application/json' } });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            store.update((s) => ({ ...s, diagnostics: data }));
            return data;
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
            throw e;
        }
    },

    async compactMailbox(payload = {}) {
        try {
            const res = await fetch('/api/p2p/mailbox/compact', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                },
                body: JSON.stringify(payload),
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            await this.loadDiagnostics();
            return data;
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
            throw e;
        }
    },
};
