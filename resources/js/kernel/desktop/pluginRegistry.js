// Plugin manifest registry (dock), parallel to widgetLoader.js. `getManifest()` returns null both for
// "unknown plugin" and "registry not loaded/failed", so license-gating callers must await `ready()`
// instead of guessing from an empty cache.

let manifests = [];
let loadPromise = null;
let loaded = false;

/** Fetch & cache the plugin manifest list; safe to call repeatedly. Failures are not cached so the next call retries. */
export function load() {
    if (loadPromise) return loadPromise;
    loadPromise = fetch('/api/plugins')
        .then((r) => {
            if (!r.ok) throw new Error(`/api/plugins ${r.status}`);
            return r.json();
        })
        .then((data) => {
            manifests = Array.isArray(data) ? data : [];
            loaded = true;
            return manifests;
        })
        .catch((e) => {
            console.warn('[pluginRegistry] failed to load manifest list', e);
            loadPromise = null;
            manifests = [];
            return manifests;
        });
    return loadPromise;
}

/**
 * Wait until the registry is actually filled from the server.
 * @returns {Promise<boolean>} false = no answer ever arrived; gating callers must treat that as "cannot decide", not "no license required".
 */
export async function ready() {
    if (loaded) return true;
    await load();
    return loaded;
}

/** Plugin manifest by slug (sync — reads the cache; null if not `load()`ed or not found). */
export function getManifest(slug) {
    return manifests.find((m) => m?.slug === slug) ?? null;
}

export const pluginRegistry = { load, ready, getManifest };

export default pluginRegistry;
