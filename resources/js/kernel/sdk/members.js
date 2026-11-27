// Transport-independent ctx members; dependencies are injected so node --test can exercise them without Vite.
import { SdkCapabilityError } from './capabilities.js';

export const SDK_HTTP_BASE = '/api/sdk/v1';

// Read-only view, so a scoped package cannot set kernel P2P state.
const readable = (store) => ({ subscribe: (...a) => store.subscribe(...a) });

// Frozen method view, so a scoped package cannot patch a kernel object other packages share.
const view = (obj) => Object.freeze(Object.fromEntries(Object.entries(obj ?? {}).map(([k, v]) => [k, typeof v === 'function' ? (...a) => v.apply(obj, a) : v])));

export class ApiError extends Error {
    constructor(status, body, message) {
        super(message);
        this.name = 'ApiError';
        this.status = status;
        this.key = body?.key ?? null;
        this.params = body?.params ?? null;
        this.body = body ?? null;
    }
}

export function createApi(slug, apiBase, { fetch: doFetch = (...a) => fetch(...a), translate = (b) => b?.message ?? 'Request failed', origin = globalThis.location?.origin ?? 'http://localhost' } = {}) {
    const headers = (init) => {
        const h = new Headers(init?.headers ?? {});
        h.set('X-DLabsOS-Request', '1');
        h.set('X-DLabsOS-Package', slug);
        if (!h.has('Accept')) h.set('Accept', 'application/json');
        return h;
    };

    const resolve = (path) => {
        if (typeof path !== 'string') throw new TypeError(`[${slug}] ctx.api: path must be a string.`);
        let target = path;
        if (!path.startsWith('/')) {
            if (!apiBase) throw new Error(`[${slug}] ctx.api: relative path "${path}" needs an apiBase in manifest.json.`);
            target = `${apiBase.replace(/\/$/, '')}/${path}`;
        }
        const url = new URL(target, origin);
        if (url.origin !== new URL(origin).origin) throw new Error(`[${slug}] ctx.api only calls this origin: "${path}".`);
        return `${url.pathname}${url.search}${url.hash}`;
    };

    const send = (url, init = {}) => doFetch(url, { ...init, headers: headers(init) });

    const json = async (url, init = {}) => {
        const body = init.body;
        const plain = body !== null && typeof body === 'object' && (Array.isArray(body) || [Object.prototype, null].includes(Object.getPrototypeOf(body)));
        let next = init;
        if (plain) {
            const h = new Headers(init.headers ?? {});
            if (!h.has('Content-Type')) h.set('Content-Type', 'application/json');
            next = { ...init, body: JSON.stringify(body), headers: h };
        }
        const response = await send(url, next);
        const data = response.status === 204 ? null : await response.json().catch(() => null);
        if (!response.ok) throw new ApiError(response.status, data, translate(data));
        return data;
    };

    return {
        base: apiBase,
        fetch: async (path, init) => send(resolve(path), init),
        json: async (path, init) => json(resolve(path), init),
        sdk: async (path, init) => json(`${SDK_HTTP_BASE}/${path.replace(/^\//, '')}`, init),
    };
}

/** Server-side per-package settings (`/api/sdk/v1/settings/{key}`); unlike storage they follow the node, not the browser. */
export function createSettings(api) {
    const path = (key) => `settings/${encodeURIComponent(key)}`;

    return {
        async get(key, fallback = null) {
            const data = await api.sdk(path(key));
            return data?.value ?? fallback;
        },
        async set(key, value) {
            const data = await api.sdk(path(key), { method: 'PUT', body: { value } });
            return data?.value;
        },
        async remove(key) {
            await api.sdk(path(key), { method: 'DELETE' });
        },
    };
}

/** `host` is kernel/notify/host.js (injected so node tests can fake it); `center` exists only with notifications.manage. */
export function createNotify(api, slug, grants, host) {
    const notify = {
        async send(n) {
            const { transient = false, present, ...data } = n ?? {};
            const meta = present ? { ...(data.meta ?? {}), present } : data.meta;
            if (transient) {
                // `presented` is null in a tab that does not present, else the channels actually used.
                const presented = host.presentLocal({ ...data, meta, source: slug, id: null });
                return { id: null, created: false, presented };
            }
            const result = await api.sdk('notifications', { method: 'POST', body: { ...data, ...(meta ? { meta } : {}) } });
            host.nudge();
            return result;
        },
        /** `resolve('dedupe-key')` or `resolve({ group_key })` marks the own notifications read. */
        async resolve(key) {
            const body = typeof key === 'string' ? { dedupe_key: key } : { group_key: key?.group_key };
            await api.sdk('notifications/resolve', { method: 'POST', body });
            await host.changed();
        },
        onPresent: (filter) => host.addFilter(slug, filter),
        permission: () => host.permission(),
        requestPermission: () => host.requestPermission(),
        stopRingtone: () => host.stopRingtone?.(),
    };

    if (grants.has('notifications.manage')) {
        const selection = (ids) => (ids === 'all' ? { all: true } : { ids });
        notify.center = Object.freeze({
            unread: readable(host.unread),
            list: (q = {}) => api.sdk(`notifications?${new URLSearchParams(Object.entries(q).filter(([, v]) => v !== undefined && v !== null && v !== '').map(([k, v]) => [k, String(v === true ? 1 : v === false ? 0 : v)]))}`),
            markRead: (ids) => host.markRead(ids),
            async remove(ids) {
                await api.sdk('notifications/delete', { method: 'POST', body: selection(ids) });
                await host.changed();
            },
            prefs: () => api.sdk('notifications/prefs'),
            osStatus: () => api.sdk('notifications/os-status'),
            async setPrefs(changes) {
                const next = await api.sdk('notifications/prefs', { method: 'PUT', body: changes });
                host.setPrefs(next);
                return next;
            },
            onChange: (cb) => host.onNotificationsChange(cb),
        });
    }

    return Object.freeze(notify);
}

/** Read-only window state for packages that react to focus (windows.observe). */
export function createWindows({ list, focused }) {
    return Object.freeze({ list: readable(list), focused: (windowId) => readable(focused(windowId)) });
}

export function createStorage(slug, store = () => {
    try { return globalThis.localStorage ?? null; } catch { return null; }
}) {
    const prefix = `dlabsos:${slug}:`;

    return {
        get(key, fallback = null) {
            const raw = store()?.getItem(prefix + key);
            if (raw === null || raw === undefined) return fallback;
            try { return JSON.parse(raw); } catch { return fallback; }
        },
        set(key, value) {
            store()?.setItem(prefix + key, JSON.stringify(value));
        },
        remove(key) {
            store()?.removeItem(prefix + key);
        },
        keys() {
            const s = store();
            if (!s) return [];
            const keys = [];
            for (let i = 0; i < s.length; i++) {
                const k = s.key(i);
                if (k?.startsWith(prefix)) keys.push(k.slice(prefix.length));
            }
            return keys;
        },
    };
}

export function scopeP2p(p2p, slug, grants) {
    const label = (capability, requested) => {
        const resolved = requested ?? slug;
        if (resolved !== slug && !grants.has(`${capability}:${resolved}`)) throw new SdkCapabilityError(slug, `${capability}:${resolved}`);
        return resolved;
    };

    const scoped = {
        status: readable(p2p.status),
        connectedPeers: readable(p2p.connectedPeers),
        ready: () => p2p.ready(),
        identity: () => p2p.identity(),
        iceServers: () => p2p.iceServers(),
        mailbox: (app) => p2p.mailbox(label('p2p.mailbox', app)),
        feed: (app) => p2p.feed(label('p2p.feed', app)),
    };

    if (grants.has('p2p.docs')) Object.assign(scoped, { doc: (t) => p2p.doc(t), topic: (id) => p2p.topic(id), listDocs: () => p2p.listDocs() });
    if (grants.has('p2p.files')) Object.assign(scoped, { sendFile: (peer, f) => p2p.sendFile(peer, f), fileUrl: (id) => p2p.fileUrl(id), pullFile: (peer, id) => p2p.pullFile(peer, id) });
    if (grants.has('p2p.signal')) scoped.signal = (peer, data) => p2p.signal(peer, data);
    if (grants.has('p2p.events')) scoped.on = (type, cb) => p2p.on(type, cb);
    if (grants.has('p2p.contacts.write')) scoped.contacts = view(p2p.contacts);
    else if (grants.has('p2p.contacts')) scoped.contacts = Object.freeze({ list: () => p2p.contacts.list(), search: (q, limit) => p2p.contacts.search(q, limit) });
    if (grants.has('p2p.admin')) Object.assign(scoped, { pinnedLinks: readable(p2p.pinnedLinks), pins: view(p2p.pins), trust: view(p2p.trust), config: view(p2p.config), lan: view(p2p.lan), presence: view(p2p.presence) });

    return Object.freeze(scoped);
}
