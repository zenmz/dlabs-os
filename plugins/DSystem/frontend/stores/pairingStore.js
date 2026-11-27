import { writable } from 'svelte/store';
import QRCode from 'qrcode';

const initialState = {
    activeSession: null,
    lanNeighbors: [],
    lanLoading: false,
    loading: false,
    error: null,
};

const store = writable(initialState);
let pollTimer = null;

function httpError(err, status, key) {
    if (err.error) return new Error(err.error);
    return Object.assign(new Error(key), { key, status });
}

export const pairingState = {
    subscribe: store.subscribe,

    async createSession(label = null) {
        store.update((s) => ({ ...s, loading: true, error: null }));
        try {
            const res = await fetch('/api/p2p/pairing/create', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                    'X-Requested-With': 'XMLHttpRequest',
                },
                body: JSON.stringify({ label }),
            });

            if (!res.ok) {
                const err = await res.json().catch(() => ({}));
                throw httpError(err, res.status, 'p2pCa.error.httpCreate');
            }

            const data = await res.json();
            let qrImageUrl = '';
            try {
                qrImageUrl = await QRCode.toDataURL(data.qr_payload, {
                    width: 256,
                    margin: 2,
                    color: {
                        dark: '#0f172a',
                        light: '#ffffff',
                    },
                });
            } catch (e) {
                console.error('Failed to generate QR code data URL:', e);
            }

            const session = {
                ...data,
                status: 'pending',
                qr_image_url: qrImageUrl,
                client: null,
            };

            store.update((s) => ({
                ...s,
                activeSession: session,
                loading: false,
                error: null,
            }));

            this.startPolling(session.token);
            return session;
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
            throw e;
        }
    },

    startPolling(token) {
        this.stopPolling();
        pollTimer = setInterval(async () => {
            try {
                const res = await fetch(`/api/p2p/pairing/session/${encodeURIComponent(token)}`, {
                    headers: { Accept: 'application/json' },
                });
                if (!res.ok) {
                    if (res.status === 404) {
                        this.stopPolling();
                        store.update((s) => ({
                            ...s,
                            activeSession: s.activeSession ? { ...s.activeSession, status: 'expired' } : null,
                        }));
                    }
                    return;
                }

                const updated = await res.json();
                store.update((s) => {
                    if (!s.activeSession || s.activeSession.token !== token) return s;
                    return {
                        ...s,
                        activeSession: {
                            ...s.activeSession,
                            ...updated,
                        },
                    };
                });

                if (updated.status === 'approved' || updated.status === 'rejected' || updated.status === 'expired') {
                    this.stopPolling();
                }
            } catch (e) {
                // Polling retry
            }
        }, 2000);
    },

    stopPolling() {
        if (pollTimer) {
            clearInterval(pollTimer);
            pollTimer = null;
        }
    },

    async joinSession(pinOrToken, clientInfo = {}) {
        store.update((s) => ({ ...s, loading: true, error: null }));
        try {
            const body = {
                pin: pinOrToken.length === 6 ? pinOrToken : undefined,
                token: pinOrToken.length !== 6 ? pinOrToken : undefined,
                endpoint_id: clientInfo.endpoint_id,
                name: clientInfo.name || clientInfo.device_name || 'Browser Node',
                ca_pubkey: clientInfo.ca_pubkey || undefined,
            };

            const res = await fetch('/api/p2p/pairing/join', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                    'X-Requested-With': 'XMLHttpRequest',
                },
                body: JSON.stringify(body),
            });

            if (!res.ok) {
                const err = await res.json().catch(() => ({}));
                throw httpError(err, res.status, 'p2pCa.error.httpJoin');
            }

            const data = await res.json();
            store.update((s) => ({ ...s, loading: false, error: null }));
            return data;
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
            throw e;
        }
    },

    async confirmSession(token, approved) {
        store.update((s) => ({ ...s, loading: true, error: null }));
        try {
            const res = await fetch('/api/p2p/pairing/confirm', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                    'X-Requested-With': 'XMLHttpRequest',
                },
                body: JSON.stringify({ token, approved }),
            });

            if (!res.ok) {
                const err = await res.json().catch(() => ({}));
                throw httpError(err, res.status, 'p2pCa.error.httpConfirm');
            }

            const data = await res.json();
            store.update((s) => {
                if (!s.activeSession || s.activeSession.token !== token) return { ...s, loading: false };
                return {
                    ...s,
                    loading: false,
                    activeSession: {
                        ...s.activeSession,
                        ...data,
                    },
                };
            });
            return data;
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
            throw e;
        }
    },

    async cancelSession(token) {
        this.stopPolling();
        try {
            await fetch('/api/p2p/pairing/cancel', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                    'X-Requested-With': 'XMLHttpRequest',
                },
                body: JSON.stringify({ token }),
            });
        } catch (e) {}

        store.update((s) => ({ ...s, activeSession: null, error: null }));
    },

    async fetchLanNeighbors() {
        store.update((s) => ({ ...s, lanLoading: true }));
        try {
            const res = await fetch('/api/p2p/pairing/lan-neighbors', {
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            const neighbors = data.neighbors || [];
            store.update((s) => ({ ...s, lanNeighbors: neighbors, lanLoading: false }));
            return neighbors;
        } catch (e) {
            store.update((s) => ({ ...s, lanLoading: false, error: e.message }));
            return [];
        }
    },

    resetError() {
        store.update((s) => ({ ...s, error: null }));
    },
};
