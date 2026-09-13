// Resolusi `manifest.description` untuk UI — dipakai baik oleh render Pusat Sistem
// maupun pencocokan Launchpad (lib/launchpad.js), supaya keduanya melihat teks yang
// SAMA. Bukan store, dan SENGAJA tidak import `lib/i18n/index.js` (top-level
// `import.meta.glob`, butuh Vite) — launchpad.js dites lewat `node --test`, jadi
// modul ini cuma bergantung catalogs.js (bebas Vite) dan menerima locale aktif
// sebagai parameter dari pemanggil (Svelte: `$locale` dari '@dlabsos/i18n').
import { snapshotCatalogs } from './i18n/catalogs.js';

const KEY = 'manifest.description';
const FALLBACK_LOCALE = 'en';

/**
 * @param {{ description?: string }} manifest
 * @param {string} ns  namespace katalog paket (slug plugin/widget)
 * @param {string} [activeLocale]  locale aktif; default 'en' untuk pemanggil non-reaktif.
 * @returns {string} deskripsi terlokalkan kalau katalog `ns` punya key
 *   `manifest.description`, jatuh ke `manifest.description` mentah kalau tidak.
 */
export function resolveDescription(manifest, ns, activeLocale = FALLBACK_LOCALE) {
    const catalogs = snapshotCatalogs();

    const fromActive = catalogs?.[activeLocale]?.[ns]?.[KEY];
    if (typeof fromActive === 'string' && fromActive) return fromActive;

    const fromFallback = catalogs?.[FALLBACK_LOCALE]?.[ns]?.[KEY];
    if (typeof fromFallback === 'string' && fromFallback) return fromFallback;

    return manifest?.description ?? '';
}
