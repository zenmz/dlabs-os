// Catalog registry, separate from index.js so package loaders can register (see registerCatalogLoader) without touching either file.
import { writable } from 'svelte/store';

const catalogs = new Map(); // locale -> Map(ns -> flat dot-key messages)
const loaders = new Map(); // `${ns}:${locale}` -> () => Promise<module>
const pendingLoads = new Map(); // keeps ensureCatalog idempotent
const requested = new Set(); // namespaces some surface asked for, reloaded when the locale changes

// Read by kernel `t`/`scopedT`/`availableLocales` via `derived`; bumped on each registration so subscribed stores recompute.
export const catalogVersion = writable(0);

function bumpVersion() {
    catalogVersion.update((v) => v + 1);
}

export function registerCatalog(ns, code, messages) {
    if (!catalogs.has(code)) catalogs.set(code, new Map());
    const nsMap = catalogs.get(code);
    nsMap.set(ns, { ...(nsMap.get(ns) ?? {}), ...messages });
    bumpVersion();
}

// Extension point: pluginLoader/widgetLoader register `() => import('plugins/{Name}/frontend/lang/{code}.json')` per package; the kernel never globs package catalogs.
export function registerCatalogLoader(ns, code, loader) {
    loaders.set(`${ns}:${code}`, loader);
}

export function hasCatalog(ns, code) {
    return Boolean(catalogs.get(code)?.has(ns));
}

export function requestedNamespaces() {
    return [...requested];
}

export async function ensureCatalog(ns, code) {
    requested.add(ns);
    if (hasCatalog(ns, code)) return;

    const loaderKey = `${ns}:${code}`;
    if (pendingLoads.has(loaderKey)) return pendingLoads.get(loaderKey);

    const loader = loaders.get(loaderKey);
    if (!loader) return;

    const promise = loader()
        .then((mod) => registerCatalog(ns, code, mod.default ?? mod))
        .finally(() => pendingLoads.delete(loaderKey));
    pendingLoads.set(loaderKey, promise);
    return promise;
}

export function snapshotCatalogs() {
    const out = {};
    for (const [locale, nsMap] of catalogs) {
        out[locale] = {};
        for (const [ns, messages] of nsMap) out[locale][ns] = messages;
    }
    return out;
}

export function availableLocalesFromCatalogs(ns) {
    const codes = [];
    for (const [locale, nsMap] of catalogs) {
        if (nsMap.has(ns)) codes.push(locale);
    }
    return codes;
}
