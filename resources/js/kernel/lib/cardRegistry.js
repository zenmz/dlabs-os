// Chat card registry: packages contribute kinds via frontend/cards.js; the card renderer never imports packages.
import { get } from 'svelte/store';
import { ensureCatalog, locale, scopedT, tSync } from './i18n/index.js';
import { hasCatalog } from './i18n/catalogs.js';
import { getManifest } from '../desktop/pluginRegistry.js';
import { license } from '../license/client.js';
import { cardLicenseBlocked, createCardRegistry, loadCardModules, ownerOf as kindOwner, watchCardLicense } from './cardRegistryCore.js';

// Lazy per package: a cards.js that throws on evaluation only loses its own cards, not the renderer module.
const cardLoaders = import.meta.glob('../../../../plugins/*/frontend/cards.js');
const manifests = import.meta.glob('../../../../plugins/*/manifest.json', { eager: true });

let registry = createCardRegistry({ cards: {}, manifests, getManifest });
let loading = null;

/** Loads all `cards.js` once; `kinds()`/`resolve()` are empty until done. */
export function ready() {
    const allLoaders = { ...cardLoaders };
    for (const [path, mod] of Object.entries(manifests)) {
        const manifest = mod?.default ?? mod;
        const folder = path.match(/\/plugins\/([^/]+)\//)?.[1];
        const slug = manifest?.slug ?? folder;
        if (slug && (manifest?.frontend?.cards || manifest?.cards_url)) {
            const cardsUrl = manifest.cards_url ?? `/api/plugins/${slug}/frontend/${(manifest.frontend.cards || 'dist/cards.js').replace(/^frontend\//, '')}`;
            allLoaders[path] = () => import(/* @vite-ignore */ cardsUrl);
        }
    }

    loading ??= loadCardModules(allLoaders)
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

/** `true` when the owner's license doesn't allow it; a trial that hasn't started counts as locked, and starts from the owner's window. */
export function ownerLicenseBlocked(kind) {
    const slug = ownerOf(kind);
    return slug ? cardLicenseBlocked(getManifest(slug)?.license, license.status) : Promise.resolve(false);
}

/** Calls `callback` whenever the owner's license decision for a kind changes; returns an unsubscribe. */
export function onOwnerLicenseChange(kind, callback) {
    const slug = ownerOf(kind);
    return slug ? watchCardLicense(getManifest(slug)?.license, license.onChange, callback) : () => {};
}

/** Kind label in the active language, or `null` if the kind doesn't resolve or its owner's catalog isn't loaded. */
export function labelFor(kind) {
    const entry = resolve(kind);
    if (!entry || !hasCatalog(entry.slug, get(locale))) return null;
    return tSync(entry.label, {}, entry.slug);
}

/** Card renderer props: `t` and `apiBase` belong to the owning package, not the rendering window. */
export function rendererProps(kind, { ref, peer = null }) {
    const slug = ownerOf(kind);
    return { kind, ref, peer, t: scopedT(slug), apiBase: `/api/plugins/${slug}` };
}
