// Shared P2P SDK (ctx.p2p): four domain-blind pipes over the iroh transport, one SSE
// connection to the p2pd daemon shared by all consumers.
// Realtime goes browser <-> local daemon (SSE + POST); Laravel (/api/p2p/*) is control-plane only.
// When the daemon is down, status.online=false, subscriptions stay safe and writes throw.

import { writable } from 'svelte/store';
import { safeCall, warn } from '../lib/log.js';

const RECONNECT_DELAY = 5000;
const LARAVEL = '/api/p2p';

// Daemon connection status for UI indicators.
export const p2pStatus = writable({ online: false, endpointId: null });

// Real per-peer iroh connection status (union across topics), distinct from p2pStatus.
export const connectedPeers = writable(new Set());

// Auto-connect pin keep-alive status: endpoint_id -> {connected, path, last_ok}.
export const pinnedLinks = writable(new Map());

let daemonBase = 'http://127.0.0.1:3040'; // overridden from /api/p2p/info
let iceServers = [];
let es = null;
let reconnectTimer = null;
let initPromise = null;

// type -> Set<callback>
const listeners = new Map();

function dispatch(evt) {
    const type = evt?.type || '*';
    for (const cb of listeners.get(type) || []) safeCall('p2p', cb, evt);
    for (const cb of listeners.get('*') || []) safeCall('p2p', cb, evt);
}

// Registered straight into `listeners` (not p2p.on(), which needs ensureInit()) so it is active before any consumer.
function onPresenceEvt(evt) {
    connectedPeers.update((set) => {
        const next = new Set(set);
        if (evt.online) next.add(evt.peer); else next.delete(evt.peer);
        return next;
    });
}
function onPresenceSnapshotEvt(evt) {
    connectedPeers.set(new Set(evt.peers));
}
listeners.set('presence', new Set([onPresenceEvt]));
listeners.set('presence_snapshot', new Set([onPresenceSnapshotEvt]));

function onPinStatusEvt(evt) {
    pinnedLinks.update((m) => {
        const next = new Map(m);
        next.set(evt.peer, { connected: !!evt.connected, path: evt.path, last_ok: evt.last_ok });
        return next;
    });
}
listeners.set('pin_status', new Set([onPinStatusEvt]));

// A lagged stream drops events but onopen won't fire again; presence/pin_status are transitions, so refetch their snapshots.
function onLaggedEvt(evt) {
    warn('p2p', `stream lagged — ${evt?.dropped ?? '?'} events dropped by daemon, refetching snapshots`);
    fetchOnlineSnapshot();
    fetchPinStatusSnapshot();
}
listeners.set('lagged', new Set([onLaggedEvt]));

// --- base64 helpers ---
function b64encodeBytes(bytes) {
    let bin = '';
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    return btoa(bin);
}
function b64decodeBytes(str) {
    const bin = atob(str);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return bytes;
}
/** Encodes to base64: Uint8Array as-is, string as utf8, anything else as JSON. */
function toB64(input) {
    if (input instanceof Uint8Array) return b64encodeBytes(input);
    if (typeof input === 'string') return b64encodeBytes(new TextEncoder().encode(input));
    return b64encodeBytes(new TextEncoder().encode(JSON.stringify(input)));
}
/** Decodes base64 to a JSON object (null if not valid JSON). */
function b64ToJson(str) {
    try { return JSON.parse(new TextDecoder().decode(b64decodeBytes(str))); } catch (_) { return null; }
}

async function loadInfo() {
    try {
        const r = await fetch(`${LARAVEL}/info`, { credentials: 'same-origin' });
        if (r.ok) {
            const info = await r.json();
            if (info?.daemon_base) daemonBase = info.daemon_base.replace(/\/$/, '');
            iceServers = Array.isArray(info?.ice) ? info.ice : [];
        }
    } catch (e) { warn('p2p', 'failed to load /info — using fallback daemon_base and ICE servers', e); }
}

async function loadIdentity() {
    try {
        const r = await fetch(`${daemonBase}/identity`);
        if (r.ok) {
            const id = (await r.json())?.endpoint_id ?? null;
            p2pStatus.update((s) => ({ ...s, endpointId: id }));
            return id;
        }
    } catch (e) { warn('p2p', 'failed to load identity (daemon down?)', e); }
    return null;
}

// SSE does not replay old events, so refetch the online snapshot on every connect.
async function fetchOnlineSnapshot() {
    try {
        const r = await fetch(`${daemonBase}/presence/online`);
        const data = await r.json().catch(() => ({}));
        if (r.ok && Array.isArray(data.peers)) dispatch({ type: 'presence_snapshot', peers: data.peers });
    }
    catch (e) { warn('p2p', 'failed to load presence/online — next NeighborUp event still applies', e); }
}

// pin_status events are not replayed, so refetch on every connect.
async function fetchPinStatusSnapshot() {
    try {
        const r = await fetch(`${daemonBase}/pins/status`);
        const data = await r.json().catch(() => ({}));
        if (r.ok && Array.isArray(data.links)) {
            const m = new Map();
            for (const l of data.links) m.set(l.peer, { connected: !!l.connected, path: l.path, last_ok: l.last_ok });
            pinnedLinks.set(m);
        }
    } catch (e) { warn('p2p', 'failed to load pins/status — next pin_status event still applies', e); }
}

function openStream() {
    if (es) { es.close(); es = null; }
    const src = new EventSource(`${daemonBase}/events`);
    es = src;
    src.onopen = () => {
        p2pStatus.update((s) => ({ ...s, online: true }));
        fetchOnlineSnapshot();
        fetchPinStatusSnapshot();
    };
    src.onmessage = (e) => {
        // A throw reaching here is a bug in dispatch() itself (listeners go through safeCall); log it.
        try { dispatch(JSON.parse(e.data)); } catch (err) { warn('p2p', 'failed to process SSE message', err); }
    };
    src.onerror = () => {
        p2pStatus.update((s) => ({ ...s, online: false }));
        src.close();
        es = null;
        clearTimeout(reconnectTimer);
        reconnectTimer = setTimeout(openStream, RECONNECT_DELAY);
    };
}

/** Lazy idempotent init: load info and identity, then open SSE. */
function ensureInit() {
    if (initPromise) return initPromise;
    initPromise = (async () => {
        await loadInfo();
        await loadIdentity();
        openStream();
    })();
    return initPromise;
}

async function daemonPost(path, body) {
    await ensureInit();
    const r = await fetch(`${daemonBase}${path}`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(body),
    });
    if (!r.ok) throw new Error(`p2pd ${path} → ${r.status}`);
    return r.json().catch(() => ({}));
}

async function daemonGet(path) {
    await ensureInit();
    const r = await fetch(`${daemonBase}${path}`);
    if (!r.ok) throw new Error(`p2pd ${path} → ${r.status}`);
    return r.json().catch(() => ({}));
}

async function laravel(path, opts = {}) {
    const r = await fetch(`${LARAVEL}${path}`, { credentials: 'same-origin', ...opts });
    if (!r.ok) throw new Error(`p2p api ${path} → ${r.status}`);
    return r.json().catch(() => ({}));
}

export const p2p = {
    status: p2pStatus,
    connectedPeers, // reactive Set<endpoint_id> of real iroh connections
    pinnedLinks,    // reactive Map<endpoint_id, {connected,path,last_ok}>

    /** Ensures connection; resolves {endpointId, ice}. Safe to call repeatedly. */
    async ready() {
        await ensureInit();
        let endpointId = null;
        p2pStatus.subscribe((s) => (endpointId = s.endpointId))();
        return { endpointId, ice: iceServers };
    },

    /** Endpoint id, null until the daemon is ready. */
    async identity() {
        await ensureInit();
        return loadIdentity();
    },

    iceServers() { return iceServers; },

    /** Subscribes to raw daemon events by type (change|topic|feed|feed_fork|feed_full|mailbox|delivered|presence|presence_snapshot|signal|file|file-progress|*). @returns unsubscribe() */
    on(type, cb) {
        ensureInit();
        if (!listeners.has(type)) listeners.set(type, new Set());
        listeners.get(type).add(cb);
        return () => listeners.get(type)?.delete(cb);
    },

    /** Opaque CRDT-LWW document. Values are opaque strings; use sub-keys for field-level concurrency. */
    doc(topic) {
        return {
            /** Subscribes/creates the doc topic; members = endpoint_ids. */
            join: (members = []) => daemonPost('/docs', { topic, members }),
            /** Registers the topic encryption key: {peer} (1:1, ECDH) or {keyHex} (group). Call before reading/writing. */
            setKey: ({ peer, keyHex } = {}) =>
                daemonPost('/docs/key', { topic, peer, key_hex: keyHex }),
            /** Sets a key; non-string values are JSON.stringify-ed. */
            put: (key, value) =>
                daemonPost('/docs/put', {
                    topic,
                    key,
                    value: typeof value === 'string' ? value : JSON.stringify(value),
                }),
            /** Deletes a key. */
            del: (key) => daemonPost('/docs/delete', { topic, key }),
            /** Sets many keys in one save + one broadcast; entries = [{key, value}]. Wire is a full snapshot per write, so N puts are quadratic. */
            putMany: (entries) =>
                daemonPost('/docs/put_many', {
                    topic,
                    entries: (entries || []).map(({ key, value }) => ({
                        key,
                        value: typeof value === 'string' ? value : JSON.stringify(value),
                    })),
                }),
            /** Forgets this topic locally (file + gossip subscription); peers keep copies and new messages rebuild it. Blobs are kept. */
            forget: () => daemonPost('/docs/forget', { topic }),
            /** All entries as {key: value}; values are JSON.parse-d with raw-string fallback. */
            entries: async () => {
                const data = await daemonGet(`/docs/entries?topic=${encodeURIComponent(topic)}`);
                const map = data?.entries ?? {};
                const out = {};
                for (const [k, v] of Object.entries(map)) {
                    try { out[k] = JSON.parse(v); } catch (_) { out[k] = v; }
                }
                return out;
            },
            /** One value, undefined if missing. */
            get: async (key) => (await p2p.doc(topic).entries())[key],
            /** Subscribes to changes of this doc; cb({key, value}), value=null means deleted. @returns unsubscribe() */
            subscribe: (cb) =>
                p2p.on('change', (e) => {
                    if (e.topic !== topic) return;
                    if (e.value == null) { safe(cb, { key: e.key, value: null }); return; }
                    let value = e.value;
                    try { value = JSON.parse(e.value); } catch (_) { /* biarkan mentah */ }
                    safe(cb, { key: e.key, value });
                }),
        };
    },

    /** Lists doc topics with entries without decrypting values. @returns [{topic, count}] */
    listDocs: async () => {
        const data = await daemonGet('/docs');
        return Array.isArray(data?.docs) ? data.docs : [];
    },

    /** Ephemeral pubsub (no persistence, no catch-up). Payload is opaque bytes. @returns handle { subscribe, publish, on } */
    topic(id) {
        return {
            /** Subscribes to the topic; mode 'ephemeral' by default. */
            subscribe: (mode = 'ephemeral', members = []) =>
                daemonPost('/topics/subscribe', { topic: id, mode, members }),
            /** Publishes; Uint8Array/string/object payload is base64-encoded (objects via JSON). */
            publish: (payload) => daemonPost('/topics/publish', { topic: id, payload: toB64(payload) }),
            /** Listens to incoming messages of this topic. cb(bytes: Uint8Array). @returns unsubscribe() */
            on: (cb) =>
                p2p.on('topic', (e) => {
                    if (e.topic !== id) return;
                    safe(cb, b64decodeBytes(e.payload));
                }),
        };
    },

    /** Append-only hashed log; daemon reports forks via `feed_fork`. @param {string} app plugin label. @returns handle { subscribe, append, inventory, get, heads, status, on, onFork } */
    feed(app) {
        return {
            /** Subscribes/creates the feed; members = endpoint_ids. */
            subscribe: (feed_id, members = []) => daemonPost('/feed/subscribe', { feed_id, members }),
            /** Appends an event; object payload becomes base64(JSON); refs = causal predecessor event_ids. @returns {event_id, seq} */
            append: (feed_id, payload, refs = []) =>
                daemonPost('/feed/append', { feed_id, app, payload: toB64(payload), refs }),
            /** Locally known events (event_id + metadata). */
            inventory: (feed_id) => daemonGet(`/feed/inventory?feed_id=${encodeURIComponent(feed_id)}`),
            /** One event, payload JSON-parsed from base64. */
            get: async (feed_id, event_id) => {
                const ev = await daemonGet(
                    `/feed/get?feed_id=${encodeURIComponent(feed_id)}&event_id=${encodeURIComponent(event_id)}`,
                );
                if (ev && typeof ev.payload === 'string') ev.payload = b64ToJson(ev.payload);
                return ev;
            },
            /** Feed head(s); more than one means a fork. */
            heads: (feed_id) => daemonGet(`/feed/heads?feed_id=${encodeURIComponent(feed_id)}`),
            /** Feed sync status. */
            status: (feed_id) => daemonGet(`/feed/status?feed_id=${encodeURIComponent(feed_id)}`),
            /** Listens to incoming feed events for this `app`; payload is JSON-parsed. @returns unsubscribe() */
            on: (cb) =>
                p2p.on('feed', (e) => {
                    if (e.app !== app) return;
                    safe(cb, {
                        feed_id: e.feed_id,
                        event_id: e.event_id,
                        refs: e.refs,
                        seq: e.seq,
                        sender: e.sender,
                        payload: b64ToJson(e.payload),
                    });
                }),
            /** Listens to feed forks. cb({feed_id,seq,a,b}). @returns unsubscribe() */
            onFork: (cb) => p2p.on('feed_fork', (e) => safe(cb, e)),
        };
    },

    /** Generic encrypted 1:1 courier. Delivery is at-least-once, not exactly-once: `id` must be unique per event and plugins must be idempotent on it. @param {string} app plugin label. @returns handle { send, on } */
    mailbox(app) {
        return {
            /** Fire-and-forget send; real confirmation is the `delivered` event (topic `mailbox:{app}:{id}`), not the return value. */
            send: (recipient, type, id, payload) =>
                daemonPost('/mailbox/send', {
                    recipient,
                    app,
                    type,
                    id,
                    payload: typeof payload === 'string' ? payload : JSON.stringify(payload),
                }),
            /** Listens to incoming mailbox for this `app`; payload is JSON-parsed. @returns unsubscribe() */
            on(cb) {
                return p2p.on('mailbox', (e) => {
                    if (e.app !== app) return;
                    let payload = e.payload;
                    try { payload = JSON.parse(e.payload); } catch (_) { /* biarkan mentah */ }
                    safe(cb, { type: e.msg_type, id: e.id, payload });
                });
            },
        };
    },

    /** Sends a file to a peer. `queued:true` means the peer is unreachable but bytes are safe on the sender daemon and `id` is valid; throws only on real failure. @returns {ok, queued, id, size} */
    async sendFile(peer, file) {
        await ensureInit();
        const mime = encodeURIComponent(file.type || 'application/octet-stream');
        const url = `${daemonBase}/blobs?peer=${encodeURIComponent(peer)}&name=${encodeURIComponent(file.name)}&mime=${mime}`;
        const r = await fetch(url, { method: 'POST', body: file });
        if (!r.ok) throw new Error(`sendFile → ${r.status}`);
        return r.json().catch(() => ({}));
    },

    /** Download URL of an incoming file. */
    fileUrl(id) {
        return `${daemonBase}/blobs/${encodeURIComponent(id)}`;
    },

    /** Ensures bytes `id` exist on the local daemon, else pulls from `peer`. Failure reason 'absent' (404) = peer lacks them; 'unreachable' (502) = peer offline, retry later. @returns {ok, cached?, size?, reason?} */
    async pullFile(peer, id) {
        await ensureInit();
        const url = `${daemonBase}/blobs/pull?peer=${encodeURIComponent(peer)}&id=${encodeURIComponent(id)}`;
        const r = await fetch(url, { method: 'POST' });
        if (!r.ok) {
            return { ok: false, status: r.status, reason: r.status === 404 ? 'absent' : 'unreachable' };
        }
        return r.json().catch(() => ({ ok: false, reason: 'absent' }));
    },

    /** Relays WebRTC signaling (SDP/ICE); media stays browser to browser. */
    async signal(peer, data) {
        return daemonPost('/signal', { peer, data });
    },

    // --- Laravel control-plane ---
    contacts: {
        list: () => laravel('/contacts'),
        // Official name comes from the nickname the peer broadcasts; trusted is true only via physical proof (mDNS neighbor or verified qrNonce).
        add: (endpoint_id, trusted, qrNonce) =>
            laravel('/contacts', {
                method: 'POST',
                headers: { 'content-type': 'application/json' },
                body: JSON.stringify({ endpoint_id, trusted: !!trusted, qr_nonce: qrNonce || undefined }),
            }),
        // Overrides the local name; null/empty local_name removes it.
        setLocalName: (endpoint_id, local_name) =>
            laravel(`/contacts/${endpoint_id}/local-name`, {
                method: 'PUT',
                headers: { 'content-type': 'application/json' },
                body: JSON.stringify({ local_name }),
            }),
        remove: (endpoint_id) => laravel(`/contacts/${endpoint_id}`, { method: 'DELETE' }),
        // Server-side directory search, so the full list is not pulled.
        search: (q, limit) =>
            laravel(`/contacts/search?q=${encodeURIComponent(q)}&limit=${limit || 20}`),
    },

    // Auto-connect is a local daemon preference (not CRDT, not synced).
    pins: {
        list: () => laravel('/pins'),
        set: (endpoint_id, pinned) =>
            laravel(`/pins/${endpoint_id}`, {
                method: 'PUT',
                headers: { 'content-type': 'application/json' },
                body: JSON.stringify({ pinned: !!pinned }),
            }),
    },

    // QR trust binding: short-lived (2 min) nonce paired with our endpoint_id.
    trust: {
        issueQrNonce: () => laravel('/trust/qr-nonce', { method: 'POST' }),
    },

    config: {
        // nickname is the broadcast handle, separate from the user_display_name Setting.
        get: () => laravel('/config'),
        set: ({ relay_url, presence_url, nickname }) =>
            laravel('/config', {
                method: 'PUT',
                headers: { 'content-type': 'application/json' },
                body: JSON.stringify({ relay_url, presence_url, nickname }),
            }),
    },

    // --- daemon-native discovery ---

    /** Peers found via mDNS on the LAN (live). */
    lan: {
        neighbors: async () => {
            const data = await daemonGet('/lan/neighbors');
            return data?.neighbors ?? [];
        },
    },

    /** Searches the public presence cache (opt-in) via the daemon proxying to the Worker. */
    presence: {
        search: async (handle) => {
            await ensureInit();
            const r = await fetch(`${daemonBase}/presence/search?handle=${encodeURIComponent(handle)}`);
            const data = (await r.json().catch(() => ({}))) || {};
            if (!r.ok) throw new Error(data.error || `presence.search → ${r.status}`);
            return data;
        },
    },
};

export default p2p;
