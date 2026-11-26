// Widget package registry, parallel to pluginLoader.js but for persistent desktop surfaces.
// manifest.json is globbed eagerly (kernel lays out rail/overlay without running bundles); main.js lazily.
import { registerCatalogLoader, tSync } from '../lib/i18n/index.js';

const manifestModules = import.meta.glob('../../../../widgets/*/manifest.json', { eager: true });
const bundleModules = import.meta.glob('../../../../widgets/*/frontend/main.js');
// Lazy per-locale catalogs; ensureCatalog() triggers the real import when the surface mounts.
const catalogModules = import.meta.glob('../../../../widgets/*/frontend/lang/*.json');

// Path segment is the package PascalCase folder name, not the slug; the slug always comes from the manifest.
function folderFromPath(path) {
    return path.match(/\/widgets\/([^/]+)\//)?.[1] ?? null;
}

const bundleBySlug = new Map();
const manifestBySlug = new Map();

for (const [path, mod] of Object.entries(manifestModules)) {
    const manifest = mod?.default ?? mod;
    const folder = folderFromPath(path);
    const slug = manifest?.slug ?? folder;
    const importer = folder ? bundleModules[`../../../../widgets/${folder}/frontend/main.js`] : null;

    if (slug) {
        manifestBySlug.set(slug, manifest);
    }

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

    if (manifest.frontend?.dist || manifest.bundle_url) {
        const declared = Array.isArray(manifest.i18n?.available);
        const available = declared ? manifest.i18n.available : ['en'];
        for (const code of available) {
            registerCatalogLoader(slug, code, () =>
                fetch(`/api/widgets/${slug}/frontend/lang/${code}.json`).then((r) => {
                    if (r.status === 404 && !declared) return {};
                    if (!r.ok) throw new Error(`Catalog ${code} not found for ${slug}`);
                    return r.json();
                })
            );
        }
    }
}

/**
 * All surfaces of all widget packages, flattened and tagged with `slug`.
 * Surface: { id, kind: 'rail'|'overlay'|'window'|'embed', provides?, order?, title?, width?, height?, slug, widgetName, license? }.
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
                // Manifest-level apiBase is copied to each surface; the kernel uses it to build ctx.
                apiBase: manifest.apiBase ?? null,
                // Optional { product_id, required, trial:{days} } used by kernel gating; null when the widget has no manifest.license.
                license: manifest.license ?? null,
                sdk: manifest.sdk ?? null,
                permissions: manifest.permissions ?? [],
            });
        }
    }

    return surfaces;
}

/**
 * Surface of kind 'window' with id = `key`, opened via openWindow({ pluginSlug: key }).
 * @returns {object|null}
 */
export function findWindowSurface(key) {
    return listWidgetSurfaces().find((s) => s.kind === 'window' && s.id === key) ?? null;
}

/**
 * Lazy-load a widget bundle; the ES module cache returns the same instance per slug, so module-level state stays singleton.
 * @returns {Promise<{ surfaces: Array, mountSurface: Function, unmountSurface: Function }>}
 */
export function loadWidget(slug) {
    const manifest = manifestBySlug.get(slug);

    if (manifest?.frontend?.dist || manifest?.bundle_url) {
        const rawDist = manifest.bundle_url ?? (manifest.frontend?.dist ? `/api/widgets/${slug}/frontend/${manifest.frontend.dist.replace(/^frontend\//, '')}` : null);
        const rawCss = manifest.css_url ?? (manifest.frontend?.css ? `/api/widgets/${slug}/frontend/${manifest.frontend.css.replace(/^frontend\//, '')}` : null);

        if (typeof document !== 'undefined' && rawCss && !document.querySelector(`link[data-widget-css="${slug}"]`)) {
            const link = document.createElement('link');
            link.rel = 'stylesheet';
            link.href = rawCss;
            link.setAttribute('data-widget-css', slug);
            document.head.appendChild(link);
        }

        if (rawDist) {
            return import(/* @vite-ignore */ rawDist);
        }
    }

    const importer = bundleBySlug.get(slug);

    if (!importer) {
        throw new Error(tSync('desktop.widgetNotFound', { slug }));
    }

    return importer();
}
