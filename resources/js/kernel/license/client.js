// Shared license SDK (ctx.license); module-level cache with fetch-on-demand, not a Svelte store.
// `onChange`/`refresh` are not realtime push on their own: `refresh` refetches manually and notifies subscribers.
// `status()` is GET (never starts a trial) while `require()` is POST because it may start a trial; the decision is always the backend's.

import { safeCall } from '../lib/log.js';

const API_BASE = '/api/licenses/decision';

const cache = new Map(); // productId → decision
const inflight = new Map(); // productId → Promise<decision>
const listeners = new Map(); // productId → Set<callback>
// Product ids that went through the gate path; otherwise an earlier `status()` caches `absent` and `require()` never starts the trial.
const gated = new Set();

function absentDecision(productId, unavailable = false) {
    return {
        product_id: productId, status: 'absent', allowed: false, license_id: null,
        effective_expiry: null, reason_code: unavailable ? 'server-unreachable' : null, trial: null,
        // Internal marker: this decision is not a server answer and must not be cached (a network blip would pin `absent`).
        _unavailable: unavailable,
    };
}

async function fetchDecision(productId, { gate = false } = {}) {
    const url = gate
        ? `${API_BASE}/${encodeURIComponent(productId)}/require`
        : `${API_BASE}/${encodeURIComponent(productId)}`;

    try {
        const r = await fetch(url, {
            method: gate ? 'POST' : 'GET',
            credentials: 'same-origin',
            // A custom header forces a CORS preflight, so other sites cannot trigger this POST via a plain form/fetch.
            headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest' },
        });
        if (!r.ok) return absentDecision(productId, true);
        return await r.json();
    } catch (_) {
        // Network/serve down: fail closed, otherwise cutting the connection would bypass the gate.
        return absentDecision(productId, true);
    }
}

function notify(productId, decision) {
    for (const cb of listeners.get(productId) || []) safeCall('license', cb, decision);
}

// Per-product request sequence: a stale response must not overwrite the cache filled by a newer request (fetch completion order is not guaranteed).
const lastSent = new Map();
let requestSeq = 0;

function load(productId, { gate = false } = {}) {
    // The first gate request per product bypasses the cache; later ones reuse the result since starting a trial is one-shot.
    const mustGate = gate && !gated.has(productId);
    // Separate queue key so simultaneous gate requests still dedupe into ONE call.
    const key = mustGate ? `gate:${productId}` : productId;

    if (!mustGate && cache.has(productId)) return Promise.resolve(cache.get(productId));
    if (inflight.has(key)) return inflight.get(key);

    const ticket = ++requestSeq;
    lastSent.set(productId, ticket);

    const promise = fetchDecision(productId, { gate }).then((decision) => {
        inflight.delete(key);

        if (decision._unavailable) {
            // Store nothing: this decision only mirrors an unreachable server and caching it would refuse the product until reload.
            return decision;
        }

        if (lastSent.get(productId) === ticket) {
            cache.set(productId, decision);
        }
        if (gate) gated.add(productId);
        return decision;
    });
    inflight.set(key, promise);
    return promise;
}

export const license = {
    /** Entitlement status for productId (cache-first). @returns {Promise<object>} LicenseDecision plain object. */
    status: (productId) => load(productId),

    /** Mount/action gate: unlike `status()`, a trial may open the door and the first real call STARTS an untried trial. */
    require: (productId) => load(productId, { gate: true }),

    /** Invalidate one productId's cache, refetch, and notify subscribers. */
    async refresh(productId) {
        cache.delete(productId);
        const decision = await load(productId);
        notify(productId, decision);
        return decision;
    },

    /** Subscribe to status changes of THIS productId; fires on `refresh(productId)` or the server's `license.entitlement-changed`. @returns unsubscribe() */
    onChange(productId, cb) {
        if (!listeners.has(productId)) listeners.set(productId, new Set());
        listeners.get(productId).add(cb);
        return () => listeners.get(productId)?.delete(cb);
    },
};

// Realtime push: the server emits EntitlementChanged when an entitlement moves. Echo may be absent (`npm run dev` without `reverb:start`); manual refresh still works.
// The cache is invalidated and refetched rather than overwritten by the payload, since the decision belongs to the server.
if (typeof window !== 'undefined' && typeof window.Echo !== 'undefined') {
    window.Echo.channel('licenses').listen('.license.entitlement-changed', (data) => {
        const productId = data?.product_id;
        if (!productId) return;
        // Only products that exist/are subscribed trigger a server call.
        if (!cache.has(productId) && !listeners.has(productId)) return;
        license.refresh(productId);
    });
}

export default license;
