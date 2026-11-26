// Plugin manifest registry (dock), parallel to widgetLoader.js. `getManifest()` returns null both for
// "unknown plugin" and "registry not loaded/failed", so license-gating callers must await `ready()`
// instead of guessing from an empty cache.
import { registerPrebuiltPlugin } from './pluginLoader.js';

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
            for (const m of manifests) {
                if (m?.frontend?.dist || m?.bundle_url) {
                    registerPrebuiltPlugin(m);
                }
            }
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

/** True once the manifest list arrived from the server; until then `getManifest()` cannot tell "missing" from "not loaded". */
export function isReady() {
    return loaded;
}

export function reload() {
    loadPromise = null;
    loaded = false;
    return load();
}

export const pluginRegistry = { load, reload, ready, getManifest, isReady };

export default pluginRegistry;
