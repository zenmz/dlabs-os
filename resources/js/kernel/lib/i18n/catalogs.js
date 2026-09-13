// Registry katalog — terpisah dari index.js supaya Agent B bisa mendaftarkan loader
// paket (lihat registerCatalogLoader di bawah) tanpa menyentuh file ini atau index.js.
import { writable } from 'svelte/store';

const catalogs = new Map(); // locale -> Map(ns -> messages flat-dot-key)
const loaders = new Map(); // `${ns}:${locale}` -> () => Promise<module>
const pendingLoads = new Map(); // `${ns}:${locale}` -> Promise, jaga ensureCatalog idempotent

// Dibaca kernel `t`/`scopedT`/`availableLocales` lewat `derived` — naik tiap kali
// katalog baru terdaftar supaya store yang sudah ter-subscribe menghitung ulang.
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

// Titik ekstensi untuk Agent B: `pluginLoader.js`/`widgetLoader.js` mendaftarkan
// `() => import('plugins/{Nama}/frontend/lang/{code}.json')` di sini per paket,
// tanpa katalog paket pernah di-glob dari kernel.
export function registerCatalogLoader(ns, code, loader) {
    loaders.set(`${ns}:${code}`, loader);
}

export function hasCatalog(ns, code) {
    return Boolean(catalogs.get(code)?.has(ns));
}

export async function ensureCatalog(ns, code) {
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
