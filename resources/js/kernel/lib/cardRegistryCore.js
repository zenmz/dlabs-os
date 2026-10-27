// Logika murni registry kartu (ADR-123); glob, manifest server, dan i18n dirakit di cardRegistry.js.
import { warn } from './log.js';

export const CARD_KIND = /^[a-z0-9-]{1,64}\.[a-z0-9-]{1,64}$/;

// Transkrip lama menyimpan tawaran paket dengan prefiks paket asalnya sebelum fitur itu pindah ke DChat.
const LEGACY_OWNERS = Object.freeze({ 'dnode.package-offer': 'dchat' });

/** Slug pemilik dari prefiks kind, tanpa melihat apa yang terdaftar; `null` bila bentuknya bukan kind. */
export function ownerOf(kind) {
    if (typeof kind !== 'string') return null;
    if (Object.hasOwn(LEGACY_OWNERS, kind)) return LEGACY_OWNERS[kind];
    if (!CARD_KIND.test(kind)) return null;
    return kind.slice(0, kind.indexOf('.'));
}

/** Gerbang lisensi kartu: hanya membaca status (GET), tak pernah `require()`, jadi merender kartu tak pernah memulai masa coba. */
export async function cardLicenseBlocked(licenseManifest, status) {
    if (!licenseManifest?.required) return false;
    if (!licenseManifest.product_id) return true;
    try {
        return !(await status(licenseManifest.product_id))?.allowed;
    } catch (_) {
        return true;
    }
}

/** Langganan perubahan lisensi pemilik kartu supaya kartu terkunci terbuka sendiri begitu trial/lisensinya aktif; tanpa blok lisensi tak ada yang dilanggan. */
export function watchCardLicense(licenseManifest, onChange, callback) {
    const productId = licenseManifest?.required ? licenseManifest.product_id : null;
    return productId ? onChange(productId, callback) : () => {};
}

function folderOf(path) {
    return path.match(/\/plugins\/([^/]+)\//)?.[1] ?? null;
}

/** Muat semua `cards.js` lazy; satu paket yang gagal di-import hanya kehilangan kartunya sendiri. */
export async function loadCardModules(loaders) {
    const entries = await Promise.all(Object.entries(loaders ?? {}).map(async ([path, load]) => {
        try {
            return [path, await load()];
        } catch (error) {
            warn('cardRegistry', `cards.js gagal dimuat, kartunya diabaikan: ${path}`, error);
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
    // Dua folder yang mengaku slug sama tak bisa dibedakan pemiliknya, jadi keduanya tak boleh menyumbang kartu.
    for (const [slug, list] of folders) {
        if (list.length < 2) continue;
        warn('cardRegistry', `slug "${slug}" diklaim lebih dari satu folder (${list.join(', ')}), kartunya ditolak`);
        for (const folder of list) slugByFolder.delete(folder);
    }
    return slugByFolder;
}

function register(byKind, slug, map) {
    for (const [kind, descriptor] of Object.entries(map)) {
        if (ownerOf(kind) !== slug) {
            warn('cardRegistry', `kind "${kind}" bukan milik paket "${slug}", ditolak`);
            continue;
        }
        if (typeof descriptor?.label !== 'string' || typeof descriptor?.load !== 'function') {
            warn('cardRegistry', `deskriptor kind "${kind}" wajib {label, load}, ditolak`);
            continue;
        }
        byKind.set(kind, Object.freeze({ slug, label: descriptor.label, load: descriptor.load }));
    }
}

// `cards`/`manifests` berbentuk hasil glob yang sudah dimuat; slug diturunkan dari manifest folder yang sama, seperti pluginLoader.js.
export function createCardRegistry({ cards, manifests, getManifest }) {
    const slugByFolder = slugsByFolder(manifests);

    const byKind = new Map();
    for (const [path, mod] of Object.entries(cards ?? {})) {
        const folder = folderOf(path);
        const slug = folder ? slugByFolder.get(folder) : null;
        try {
            const map = mod?.default ?? mod;
            if (!slug || !map || typeof map !== 'object') {
                warn('cardRegistry', `cards.js tanpa manifest paket yang unik atau bukan peta kind, diabaikan: ${path}`);
                continue;
            }
            const accepted = new Map();
            register(accepted, slug, map);
            for (const [kind, entry] of accepted) byKind.set(kind, entry);
        } catch (error) {
            warn('cardRegistry', `cards.js tak bisa dibaca, kartunya diabaikan: ${path}`, error);
        }
    }

    return {
        kinds: () => new Set(byKind.keys()),
        ownerOf,
        /** `{slug, label, load}` atau `null` bila kind tak terdaftar atau paket pemiliknya tak ada di daftar manifest server. */
        resolve(kind) {
            const entry = byKind.get(kind);
            if (!entry || !getManifest(entry.slug)) return null;
            return entry;
        },
    };
}
