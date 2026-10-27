// Registry kartu chat (ADR-123): paket menyumbang kind lewat frontend/cards.js, perender kartu tak pernah meng-import paketnya.
import { get } from 'svelte/store';
import { ensureCatalog, locale, scopedT, tSync } from './i18n/index.js';
import { hasCatalog } from './i18n/catalogs.js';
import { getManifest } from '../desktop/pluginRegistry.js';
import { license } from '../license/client.js';
import { cardLicenseBlocked, createCardRegistry, loadCardModules, ownerOf as kindOwner, watchCardLicense } from './cardRegistryCore.js';

// Lazy per paket: cards.js yang melempar saat dievaluasi hanya kehilangan kartunya sendiri, bukan memecah modul perender.
const cardLoaders = import.meta.glob('../../../../plugins/*/frontend/cards.js');
const manifests = import.meta.glob('../../../../plugins/*/manifest.json', { eager: true });

let registry = createCardRegistry({ cards: {}, manifests, getManifest });
let loading = null;

/** Muat semua `cards.js` sekali; sebelum selesai `kinds()`/`resolve()` kosong. */
export function ready() {
    loading ??= loadCardModules(cardLoaders)
        .then((cards) => {
            registry = createCardRegistry({ cards, manifests, getManifest });
        })
        .catch((error) => {
            loading = null;
            throw error;
        });
    return loading;
}

export const ownerOf = kindOwner;

export function kinds() {
    return registry.kinds();
}

export function resolve(kind) {
    return registry.resolve(kind);
}

export function ensureOwnerCatalog(kind) {
    const slug = ownerOf(kind);
    return slug ? ensureCatalog(slug, get(locale)) : Promise.resolve();
}

/** `true` bila lisensi pemilik belum mengizinkan; masa coba yang belum dimulai juga terhitung terkunci, dimulai dari window pemiliknya. */
export function ownerLicenseBlocked(kind) {
    const slug = ownerOf(kind);
    return slug ? cardLicenseBlocked(getManifest(slug)?.license, license.status) : Promise.resolve(false);
}

/** Panggil `callback` tiap kali keputusan lisensi pemilik kind berubah; mengembalikan pelepas. */
export function onOwnerLicenseChange(kind, callback) {
    const slug = ownerOf(kind);
    return slug ? watchCardLicense(getManifest(slug)?.license, license.onChange, callback) : () => {};
}

/** Label kind dalam bahasa aktif, atau `null` bila kind tak ter-resolve atau katalog pemiliknya belum dimuat. */
export function labelFor(kind) {
    const entry = resolve(kind);
    if (!entry || !hasCatalog(entry.slug, get(locale))) return null;
    return tSync(entry.label, {}, entry.slug);
}

/** Prop renderer kartu: `t` dan `apiBase` milik paket pemilik, bukan milik jendela yang merender. */
export function rendererProps(kind, { ref, peer = null }) {
    const slug = ownerOf(kind);
    return { kind, ref, peer, t: scopedT(slug), apiBase: `/api/plugins/${slug}` };
}
