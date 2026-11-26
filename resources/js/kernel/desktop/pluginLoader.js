// Dock plugin package registry, parallel to widgetLoader.js.
// The package path segment is the PascalCase folder name, not the slug, so the slug→bundle map is built from manifests (EAGER glob: small, and needed before any bundle is fetched). main.js stays LAZY.
import { registerCatalogLoader, tSync } from '../lib/i18n/index.js';

const manifestModules = import.meta.glob('../../../../plugins/*/manifest.json', { eager: true });
const bundleModules = import.meta.glob('../../../../plugins/*/frontend/main.js');
// LAZY catalog per locale: only the loader is registered here; ensureCatalog() (Window.svelte) triggers the real import when the plugin window opens.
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

    if (manifest.frontend?.dist || manifest.bundle_url) {
        registerPrebuiltCatalogLoaders(slug, manifest);
    }
}

function registerPrebuiltCatalogLoaders(slug, manifest) {
    const declared = Array.isArray(manifest?.i18n?.available);
    const available = declared ? manifest.i18n.available : ['en'];
    for (const code of available) {
        registerCatalogLoader(slug, code, () =>
            fetch(`/api/plugins/${slug}/frontend/lang/${code}.json`).then((r) => {
                if (r.status === 404 && !declared) return {};
                if (!r.ok) throw new Error(`Catalog ${code} not found for ${slug}`);
                return r.json();
            })
        );
    }
}

/**
 * Registers or updates a prebuilt plugin manifest loaded from `GET /api/plugins`.
 */
export function registerPrebuiltPlugin(manifest) {
    const slug = manifest?.slug;
    if (!slug) return;
    manifestBySlug.set(slug, manifest);
    if (manifest.frontend?.dist || manifest.bundle_url) {
        registerPrebuiltCatalogLoaders(slug, manifest);
    }
}

/**
 * Plugin manifest as-is from the filesystem (build-time glob).
 * Unlike pluginRegistry.getManifest() (from `/api/plugins`), `headless` packages are skipped by PluginManager::all() yet remain loadable; callers needing a headless manifest must use this.
 */
export function pluginManifest(slug) {
    return manifestBySlug.get(slug) ?? null;
}

export function pluginSlugs() {
    return [...manifestBySlug.keys()];
}

export function loadPlugin(slug) {
    const manifest = manifestBySlug.get(slug);

    if (manifest?.frontend?.dist || manifest?.bundle_url) {
        const rawDist = manifest.bundle_url ?? (manifest.frontend?.dist ? `/api/plugins/${slug}/frontend/${manifest.frontend.dist.replace(/^frontend\//, '')}` : null);
        const rawCss = manifest.css_url ?? (manifest.frontend?.css ? `/api/plugins/${slug}/frontend/${manifest.frontend.css.replace(/^frontend\//, '')}` : null);

        if (typeof document !== 'undefined' && rawCss && !document.querySelector(`link[data-plugin-css="${slug}"]`)) {
            const link = document.createElement('link');
            link.rel = 'stylesheet';
            link.href = rawCss;
            link.setAttribute('data-plugin-css', slug);
            document.head.appendChild(link);
        }

        if (rawDist) {
            return import(/* @vite-ignore */ rawDist);
        }
    }

    const importer = bySlug.get(slug);
    if (!importer) {
        throw new Error(tSync('desktop.pluginNotFound', { slug }));
    }
    return importer();
}
