// Kernel i18n runtime. Hand-written (not svelte-i18n/i18next) because packages ship as source and the host
// recompiles them — an npm dep in a package catalog would break the platform contract.
// Catalogs are FLAT dot-key objects (e.g. {"apiError.generic": "..."}), not nested; format.js looks keys up verbatim.
import { derived, get, writable } from 'svelte/store';
import { resolveMessage } from './format.js';
import { catalogVersion, ensureCatalog as ensureOne, registerCatalog, registerCatalogLoader, snapshotCatalogs, availableLocalesFromCatalogs, requestedNamespaces } from './catalogs.js';

export { registerCatalog, registerCatalogLoader };

const FALLBACK_LOCALE = 'en';
const STORAGE_KEY = 'workspace.locale.v1';
const KERNEL_NS = 'kernel';
const dev = Boolean(import.meta.env?.DEV);

function loadInitialLocale() {
    try {
        const boot = window.__DLABS_BOOT__?.locale;
        if (typeof boot === 'string' && boot) return boot;
    } catch {
        // window.__DLABS_BOOT__ missing (SSR/test) — fall through to the next fallback.
    }
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        if (raw) return raw;
    } catch {
        // localStorage unavailable (private mode etc.) — use the default fallback.
    }
    return FALLBACK_LOCALE;
}

export const locale = writable(loadInitialLocale());

// Loads the fallback too: a package id.json may lack keys, and they must resolve to en, not the raw key.
export function ensureCatalog(ns, code) {
    return Promise.all([ensureOne(ns, code), code === FALLBACK_LOCALE ? null : ensureOne(ns, FALLBACK_LOCALE)]);
}

locale.subscribe((value) => {
    try {
        localStorage.setItem(STORAGE_KEY, value);
    } catch {
        // localStorage unavailable — the locale just is not persisted in the local cache.
    }
    if (typeof document !== 'undefined') document.documentElement.lang = value;
    // Package catalogs are lazy per locale; already-mounted windows/widgets would otherwise keep showing the old language.
    for (const ns of requestedNamespaces()) ensureCatalog(ns, value);
});

// Backend persistence (Setting) lives in desktop/localeStore.js; this module is only the runtime source of truth.
export function setLocale(code) {
    locale.set(code);
}

export const availableLocales = derived(catalogVersion, () => availableLocalesFromCatalogs(KERNEL_NS));

// Small kernel catalog, eager — needed before the first render (package catalogs are lazy via registerCatalogLoader/ensureCatalog in catalogs.js).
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

// For non-Svelte modules (`.js` stores, libs) that cannot use `{$t(...)}` in a template.
export function tSync(key, params, ns = KERNEL_NS) {
    return translate(ns, key, params, get(locale));
}

export const fmt = derived(locale, ($locale) => ({
    number: (value, options) => new Intl.NumberFormat($locale, options).format(value),
    date: (value, options) => new Intl.DateTimeFormat($locale, options).format(value),
    time: (value, options) => new Intl.DateTimeFormat($locale, { timeStyle: 'short', ...options }).format(value),
    relative: (value, unit, options) => new Intl.RelativeTimeFormat($locale, options).format(value, unit),
}));
