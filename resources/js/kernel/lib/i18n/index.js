// Runtime i18n kernel. Ditulis sendiri (bukan svelte-i18n/i18next) karena paket
// dikirim sebagai source dan di-compile ulang host — dep npm di katalog paket akan
// memecah kontrak platform. Lihat docs/00-reference/50-workspace/90-i18n.md.
//
// Format katalog: OBJEK FLAT dot-key (mis. {"apiError.generic": "..."}), BUKAN
// object bersarang — resolver di format.js mencari key persis apa adanya, tanpa
// traversal path. Konsisten di semua katalog (kernel & paket).
import { derived, get, writable } from 'svelte/store';
import { resolveMessage } from './format.js';
import { catalogVersion, ensureCatalog, registerCatalog, registerCatalogLoader, snapshotCatalogs, availableLocalesFromCatalogs } from './catalogs.js';

export { registerCatalog, registerCatalogLoader, ensureCatalog };

const FALLBACK_LOCALE = 'en';
const STORAGE_KEY = 'workspace.locale.v1';
const KERNEL_NS = 'kernel';
const dev = Boolean(import.meta.env?.DEV);

function loadInitialLocale() {
    try {
        const boot = window.__DLABS_BOOT__?.locale;
        if (typeof boot === 'string' && boot) return boot;
    } catch {
        // window.__DLABS_BOOT__ tak ada (SSR/test) — lanjut ke fallback berikutnya.
    }
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        if (raw) return raw;
    } catch {
        // localStorage tidak tersedia (private mode dsb) — pakai fallback default.
    }
    return FALLBACK_LOCALE;
}

export const locale = writable(loadInitialLocale());

locale.subscribe((value) => {
    try {
        localStorage.setItem(STORAGE_KEY, value);
    } catch {
        // localStorage tidak tersedia — locale cukup tidak ter-persist di cache lokal.
    }
});

// Persistensi ke backend (Setting) ada di desktop/localeStore.js, bukan di sini —
// modul ini cuma sumber kebenaran runtime; localeStore.js menjembatani ke server.
export function setLocale(code) {
    locale.set(code);
}

export const availableLocales = derived(catalogVersion, () => availableLocalesFromCatalogs(KERNEL_NS));

// Katalog kernel kecil, eager — dibutuhkan sebelum frame pertama render (beda dari
// katalog paket yang lazy lewat registerCatalogLoader/ensureCatalog di catalogs.js).
const kernelCatalogModules = import.meta.glob('../../lang/*.json', { eager: true });
for (const path in kernelCatalogModules) {
    const match = path.match(/([a-zA-Z0-9-]+)\.json$/);
    if (match) registerCatalog(KERNEL_NS, match[1], kernelCatalogModules[path].default ?? kernelCatalogModules[path]);
}

function translate(ns, key, params, activeLocale) {
    return resolveMessage({
        key,
        ns,
        params,
        catalogs: snapshotCatalogs(),
        activeLocale,
        fallbackLocale: FALLBACK_LOCALE,
        dev,
    });
}

export const t = derived([locale, catalogVersion], ([$locale]) => (key, params) => translate(KERNEL_NS, key, params, $locale));

export function scopedT(ns) {
    return derived([locale, catalogVersion], ([$locale]) => (key, params) => translate(ns, key, params, $locale));
}

// Untuk modul non-Svelte (store `.js`, lib) yang tak bisa `{$t(...)}` di template.
export function tSync(key, params, ns = KERNEL_NS) {
    return translate(ns, key, params, get(locale));
}

export const fmt = derived(locale, ($locale) => ({
    number: (value, options) => new Intl.NumberFormat($locale, options).format(value),
    date: (value, options) => new Intl.DateTimeFormat($locale, options).format(value),
    time: (value, options) => new Intl.DateTimeFormat($locale, { timeStyle: 'short', ...options }).format(value),
    relative: (value, unit, options) => new Intl.RelativeTimeFormat($locale, options).format(value, unit),
}));
