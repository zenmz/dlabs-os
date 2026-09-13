// Registri paket plugin dock — sejajar dengan widgetLoader.js.
//
// Segmen path paket adalah nama folder PascalCase, bukan slug, jadi peta
// slug→bundle dibangun dari manifest (di-glob EAGER; manifest kecil dan
// dibutuhkan sebelum bundle mana pun boleh di-fetch). main.js tetap LAZY:
// baru benar-benar diambil saat window plugin dibuka.
import { registerCatalogLoader } from '@dlabsos/i18n';

const manifestModules = import.meta.glob('../../../../plugins/*/manifest.json', { eager: true });
const bundleModules = import.meta.glob('../../../../plugins/*/frontend/main.js');
// Katalog LAZY per locale — hanya loader-nya didaftarkan di sini; ensureCatalog()
// (Window.svelte) yang memicu import sungguhan saat window plugin itu dibuka.
const catalogModules = import.meta.glob('../../../../plugins/*/frontend/lang/*.json');

const bySlug = new Map();
const manifestBySlug = new Map();

for (const [path, mod] of Object.entries(manifestModules)) {
    const manifest = mod?.default ?? mod;
    const folder = path.match(/\/plugins\/([^/]+)\//)?.[1];
    const slug = manifest?.slug ?? folder;

    if (!slug || !folder) {
        continue;
    }

    manifestBySlug.set(slug, manifest);

    const importer = bundleModules[`../../../../plugins/${folder}/frontend/main.js`];

    if (importer) {
        bySlug.set(slug, importer);
    }

    for (const [catalogPath, catalogImporter] of Object.entries(catalogModules)) {
        const catalogFolder = catalogPath.match(/\/plugins\/([^/]+)\/frontend\/lang\//)?.[1];
        if (catalogFolder !== folder) continue;
        const code = catalogPath.match(/([a-zA-Z0-9-]+)\.json$/)?.[1];
        if (code) registerCatalogLoader(slug, code, catalogImporter);
    }
}

/**
 * Manifest plugin apa adanya dari filesystem (glob build-time).
 *
 * BEDA dengan pluginRegistry.getManifest() yang bersumber `/api/plugins`: paket
 * `headless` sengaja dilewati PluginManager::all(), jadi ia tak pernah muncul di sana
 * padahal modulnya tetap bisa dimuat. Pemanggil yang butuh manifest paket headless
 * (mis. cardLoader) wajib lewat sini.
 */
export function pluginManifest(slug) {
    return manifestBySlug.get(slug) ?? null;
}

export function pluginSlugs() {
    return [...manifestBySlug.keys()];
}

export function loadPlugin(slug) {
    const importer = bySlug.get(slug);
    if (!importer) {
        throw new Error(`Plugin "${slug}" tidak ditemukan di plugins/`);
    }
    return importer();
}
