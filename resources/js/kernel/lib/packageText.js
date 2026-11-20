// Resolves `manifest.description` for the UI, shared by System Center and Launchpad matching so both see the same text.
// Deliberately avoids lib/i18n/index.js (import.meta.glob needs Vite; launchpad.js is tested via `node --test`) and takes the active locale as a parameter.
import { snapshotCatalogs } from './i18n/catalogs.js';

const KEY = 'manifest.description';
const FALLBACK_LOCALE = 'en';

/**
 * @param {{ description?: string }} manifest
 * @param {string} ns  package catalog namespace (plugin/widget slug)
 * @param {string} [activeLocale]  active locale; defaults to 'en' for non-reactive callers.
 * @returns {string} localized description if catalog `ns` has the key `manifest.description`, else the raw `manifest.description`.
 */
export function resolveDescription(manifest, ns, activeLocale = FALLBACK_LOCALE) {
    const catalogs = snapshotCatalogs();

    const fromActive = catalogs?.[activeLocale]?.[ns]?.[KEY];
    if (typeof fromActive === 'string' && fromActive) return fromActive;

    const fromFallback = catalogs?.[FALLBACK_LOCALE]?.[ns]?.[KEY];
    if (typeof fromFallback === 'string' && fromFallback) return fromFallback;

    return manifest?.description ?? '';
}
