// Pure chat card registry logic; glob, server manifest and i18n are wired in cardRegistry.js.
import { warn } from './log.js';

export const CARD_KIND = /^[a-z0-9-]{1,64}\.[a-z0-9-]{1,64}$/;

// Old transcripts stored package offers under the origin package prefix, before that feature moved to DChat.
const LEGACY_OWNERS = Object.freeze({ 'dnode.package-offer': 'dchat' });

/** Owner slug from the kind prefix, without checking what is registered; `null` if not a kind shape. */
export function ownerOf(kind) {
    if (typeof kind !== 'string') return null;
    if (Object.hasOwn(LEGACY_OWNERS, kind)) return LEGACY_OWNERS[kind];
    if (!CARD_KIND.test(kind)) return null;
    return kind.slice(0, kind.indexOf('.'));
}

/** Card license gate: read-only status (GET), never `require()`, so rendering a card never starts a trial. */
export async function cardLicenseBlocked(licenseManifest, status) {
    if (!licenseManifest?.required) return false;
    if (!licenseManifest.product_id) return true;
    try {
        return !(await status(licenseManifest.product_id))?.allowed;
    } catch (_) {
        return true;
    }
}

/** Subscribes to the card owner license so a locked card opens itself once the trial/license is active; no license block, nothing subscribed. */
export function watchCardLicense(licenseManifest, onChange, callback) {
    const productId = licenseManifest?.required ? licenseManifest.product_id : null;
    return productId ? onChange(productId, callback) : () => {};
}

function folderOf(path) {
    return path.match(/\/plugins\/([^/]+)\//)?.[1] ?? null;
}

/** Lazily loads all `cards.js`; a package that fails to import only loses its own cards. */
export async function loadCardModules(loaders) {
    const entries = await Promise.all(Object.entries(loaders ?? {}).map(async ([path, load]) => {
        try {
            return [path, await load()];
        } catch (error) {
            warn('cardRegistry', `cards.js failed to load, its cards are ignored: ${path}`, error);
            return null;
        }
    }));
    return Object.fromEntries(entries.filter(Boolean));
}

function slugsByFolder(manifests) {
    const slugByFolder = new Map();
    const folders = new Map();
    for (const [path, mod] of Object.entries(manifests ?? {})) {
        const folder = folderOf(path);
        if (!folder) continue;
        const slug = (mod?.default ?? mod)?.slug ?? folder;
        slugByFolder.set(folder, slug);
        folders.set(slug, [...(folders.get(slug) ?? []), folder]);
    }
    // Two folders claiming the same slug cannot be told apart, so neither may contribute cards.
    for (const [slug, list] of folders) {
        if (list.length < 2) continue;
        warn('cardRegistry', `slug "${slug}" claimed by more than one folder (${list.join(', ')}), its cards are rejected`);
        for (const folder of list) slugByFolder.delete(folder);
    }
    return slugByFolder;
}

function register(byKind, slug, map) {
    for (const [kind, descriptor] of Object.entries(map)) {
        if (ownerOf(kind) !== slug) {
            warn('cardRegistry', `kind "${kind}" does not belong to package "${slug}", rejected`);
            continue;
        }
        if (typeof descriptor?.label !== 'string' || typeof descriptor?.load !== 'function') {
            warn('cardRegistry', `kind "${kind}" descriptor must be {label, load}, rejected`);
            continue;
        }
        byKind.set(kind, Object.freeze({ slug, label: descriptor.label, load: descriptor.load }));
    }
}

// `cards`/`manifests` are loaded glob results; the slug derives from the same-folder manifest, like pluginLoader.js.
export function createCardRegistry({ cards, manifests, getManifest }) {
    const slugByFolder = slugsByFolder(manifests);

    const byKind = new Map();
    for (const [path, mod] of Object.entries(cards ?? {})) {
        const folder = folderOf(path);
        const slug = folder ? slugByFolder.get(folder) : null;
        try {
            const map = mod?.default ?? mod;
            if (!slug || !map || typeof map !== 'object') {
                warn('cardRegistry', `cards.js without a unique package manifest or not a kind map, ignored: ${path}`);
                continue;
            }
            const accepted = new Map();
            register(accepted, slug, map);
            for (const [kind, entry] of accepted) byKind.set(kind, entry);
        } catch (error) {
            warn('cardRegistry', `cards.js unreadable, its cards are ignored: ${path}`, error);
        }
    }

    return {
        kinds: () => new Set(byKind.keys()),
        ownerOf,
        /** `{slug, label, load}` or `null` if the kind is unregistered or its owner package is not in the server manifest list. */
        resolve(kind) {
            const entry = byKind.get(kind);
            if (!entry || !getManifest(entry.slug)) return null;
            return entry;
        },
    };
}
