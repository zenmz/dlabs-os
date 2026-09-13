// Registri paket plugin dock — sejajar dengan widgetLoader.js.
//
// Segmen path paket adalah nama folder PascalCase, bukan slug, jadi peta
// slug→bundle dibangun dari manifest (di-glob EAGER; manifest kecil dan
// dibutuhkan sebelum bundle mana pun boleh di-fetch). main.js tetap LAZY:
// baru benar-benar diambil saat window plugin dibuka.
const manifestModules = import.meta.glob('../../../../plugins/*/manifest.json', { eager: true });
const bundleModules = import.meta.glob('../../../../plugins/*/frontend/main.js');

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
