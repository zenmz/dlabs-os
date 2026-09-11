// Registri paket plugin dock — sejajar dengan widgetLoader.js.
//
// Segmen path paket adalah nama folder PascalCase, bukan slug, jadi peta
// slug→bundle dibangun dari manifest (di-glob EAGER; manifest kecil dan
// dibutuhkan sebelum bundle mana pun boleh di-fetch). main.js tetap LAZY:
// baru benar-benar diambil saat window plugin dibuka.
const manifestModules = import.meta.glob('../../../../plugins/*/manifest.json', { eager: true });
const bundleModules = import.meta.glob('../../../../plugins/*/frontend/main.js');

const bySlug = new Map();

for (const [path, mod] of Object.entries(manifestModules)) {
    const manifest = mod?.default ?? mod;
    const folder = path.match(/\/plugins\/([^/]+)\//)?.[1];
    const slug = manifest?.slug ?? folder;

    if (!slug || !folder) {
        continue;
    }

    const importer = bundleModules[`../../../../plugins/${folder}/frontend/main.js`];

    if (importer) {
        bySlug.set(slug, importer);
    }
}

export function loadPlugin(slug) {
    const importer = bySlug.get(slug);
    if (!importer) {
        throw new Error(`Plugin "${slug}" tidak ditemukan di plugins/`);
    }
    return importer();
}
