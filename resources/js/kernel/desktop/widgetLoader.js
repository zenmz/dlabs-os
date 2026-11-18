// Registry paket widget — paralel dengan pluginLoader.js, tapi untuk SURFACE
// desktop persisten (kartu rail, panel overlay, window), bukan app dock.
//
// - manifest.json di-glob EAGER: kernel butuh daftar surface (kind/order/title)
//   untuk menata rail/overlay TANPA harus mengeksekusi bundle widget dulu.
// - main.js di-glob LAZY: baru di-fetch saat surface benar-benar di-mount
//   (rail/overlay saat load desktop; window saat openWindow).
import { registerCatalogLoader, tSync } from '@dlabsos/i18n';

const manifestModules = import.meta.glob('../../../../widgets/*/manifest.json', { eager: true });
const bundleModules = import.meta.glob('../../../../widgets/*/frontend/main.js');
// Katalog LAZY per locale — loader saja yang didaftarkan di sini; ensureCatalog()
// (WidgetHost/Window.svelte) memicu import sungguhan saat surface-nya dimount.
const catalogModules = import.meta.glob('../../../../widgets/*/frontend/lang/*.json');

// Segmen path adalah nama folder PascalCase paket, bukan slug — dipakai untuk
// menemukan bundle-nya, sedangkan slug selalu datang dari manifest.
function folderFromPath(path) {
    return path.match(/\/widgets\/([^/]+)\//)?.[1] ?? null;
}

const bundleBySlug = new Map();

for (const [path, mod] of Object.entries(manifestModules)) {
    const manifest = mod?.default ?? mod;
    const folder = folderFromPath(path);
    const slug = manifest?.slug ?? folder;
    const importer = folder ? bundleModules[`../../../../widgets/${folder}/frontend/main.js`] : null;

    if (slug && importer) {
        bundleBySlug.set(slug, importer);
    }

    if (!slug || !folder) continue;
    for (const [catalogPath, catalogImporter] of Object.entries(catalogModules)) {
        const catalogFolder = catalogPath.match(/\/widgets\/([^/]+)\/frontend\/lang\//)?.[1];
        if (catalogFolder !== folder) continue;
        const code = catalogPath.match(/([a-zA-Z0-9-]+)\.json$/)?.[1];
        if (code) registerCatalogLoader(slug, code, catalogImporter);
    }
}

/**
 * Daftar SEMUA surface dari semua paket widget, di-flatten + di-tag `slug`.
 * Tiap surface: { id, kind: 'rail'|'overlay'|'window', order?, title?, width?, height?, slug, widgetName, license? }.
 * @returns {Array<object>}
 */
export function listWidgetSurfaces() {
    const surfaces = [];

    for (const [path, mod] of Object.entries(manifestModules)) {
        const manifest = mod?.default ?? mod;
        const slug = manifest?.slug ?? folderFromPath(path);

        if (!slug || !Array.isArray(manifest?.surfaces)) {
            continue;
        }

        for (const surface of manifest.surfaces) {
            surfaces.push({
                ...surface,
                slug,
                widgetName: manifest.name ?? slug,
                // apiBase level-manifest ikut di tiap surface — dipakai kernel saat
                // membangun ctx (widget backend seperti ai-chat: '/api/ai-chat').
                apiBase: manifest.apiBase ?? null,
                // Field opsional { product_id, required, trial:{days} } — dipakai loader
                // gating kernel (lihat docs/00-reference/60-licensing/README.md). null kalau
                // widget tak punya manifest.license (free, default).
                license: manifest.license ?? null,
            });
        }
    }

    return surfaces;
}

/**
 * Surface bertipe 'window' dengan id = `key` (dipakai Window.svelte menggantikan
 * BUILTIN_LOADERS — window dibuka via openWindow({ pluginSlug: key })).
 * @returns {object|null}
 */
export function findWindowSurface(key) {
    return listWidgetSurfaces().find((s) => s.kind === 'window' && s.id === key) ?? null;
}

/**
 * Lazy-load bundle widget. ES module cache menjamin pemanggilan berulang untuk
 * slug yang sama mengembalikan instance modul yang SAMA — jadi state level-modul
 * (mis. metricsStore singleton) tetap tunggal walau di-mount di banyak surface.
 * @returns {Promise<{ surfaces: Array, mountSurface: Function, unmountSurface: Function }>}
 */
export function loadWidget(slug) {
    const importer = bundleBySlug.get(slug);

    if (!importer) {
        throw new Error(tSync('desktop.widgetNotFound', { slug }));
    }

    return importer();
}
