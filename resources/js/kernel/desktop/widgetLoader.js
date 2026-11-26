// Widget package registry, parallel to pluginLoader.js but for persistent desktop surfaces.
// Seeded from build-time manifests so first paint works offline, then synchronized with `GET /api/widgets` for runtime-installed widgets.
import { writable } from 'svelte/store';
import { registerCatalogLoader, tSync } from '../lib/i18n/index.js';
import { loadPrebuiltBundle, registerPrebuiltCatalogLoaders } from './prebuiltLoader.js';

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
const buildManifests = [];
let loadPromise = null;
let loaded = false;

for (const [path, mod] of Object.entries(manifestModules)) {
    const manifest = mod?.default ?? mod;
    const folder = folderFromPath(path);
    const slug = manifest?.slug ?? folder;
    const importer = folder ? bundleModules[`../../../../widgets/${folder}/frontend/main.js`] : null;

    if (slug) {
        manifestBySlug.set(slug, manifest);
        buildManifests.push({ slug, manifest });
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
        registerPrebuiltCatalogLoaders('widgets', slug, manifest);
    }
}

function surfacesFromManifest(manifest, fallbackSlug) {
    const slug = manifest?.slug ?? fallbackSlug;
    if (!slug || !Array.isArray(manifest?.surfaces)) {
        return [];
    }
    return manifest.surfaces.map((surface) => ({
        ...surface,
        slug,
        widgetName: manifest.name ?? slug,
        // Manifest-level apiBase is copied to each surface; the kernel uses it to build ctx.
        apiBase: manifest.apiBase ?? null,
        // Optional { product_id, required, trial:{days} } used by kernel gating; null when the widget has no manifest.license.
        license: manifest.license ?? null,
        sdk: manifest.sdk ?? null,
        permissions: manifest.permissions ?? [],
    }));
}

function buildAllSurfaces() {
    const surfaces = [];
    for (const [slug, manifest] of manifestBySlug.entries()) {
        surfaces.push(...surfacesFromManifest(manifest, slug));
    }
    return surfaces;
}

/** Reactive list of all widget surfaces (seeded from build-time manifests, updated on `loadWidgets()` / `reloadWidgets()`). */
export const widgetSurfaces = writable(buildAllSurfaces());

/**
 * Registers or updates a widget manifest returned by `GET /api/widgets`.
 */
export function registerPrebuiltWidget(manifest) {
    const slug = manifest?.slug;
    if (!slug) return;
    manifestBySlug.set(slug, manifest);
    if (manifest.frontend?.dist || manifest.bundle_url) {
        registerPrebuiltCatalogLoaders('widgets', slug, manifest);
    }
}

/**
 * Fetch and apply live installed widget manifests from `/api/widgets`.
 * Leaves build-time manifests intact if the fetch fails (e.g. offline test environments).
 */
export function loadWidgets() {
    if (loadPromise) return loadPromise;
    loadPromise = fetch('/api/widgets')
        .then((r) => {
            if (!r.ok) throw new Error(`/api/widgets ${r.status}`);
            return r.json();
        })
        .then((data) => {
            const list = Array.isArray(data) ? data : [];
            manifestBySlug.clear();
            for (const m of list) {
                registerPrebuiltWidget(m);
            }
            loaded = true;
            const next = buildAllSurfaces();
            widgetSurfaces.set(next);
            return list;
        })
        .catch((e) => {
            console.warn('[widgetLoader] failed to load widget manifest list', e);
            loadPromise = null;
            return buildManifests.map((entry) => entry.manifest);
        });
    return loadPromise;
}

export function reloadWidgets() {
    loadPromise = null;
    loaded = false;
    return loadWidgets();
}

export async function widgetsReady() {
    if (loaded) return true;
    await loadWidgets();
    return loaded;
}

/**
 * All surfaces of all widget packages, flattened and tagged with `slug`.
 * Surface: { id, kind: 'rail'|'overlay'|'window'|'embed', provides?, order?, title?, width?, height?, slug, widgetName, license? }.
 * @returns {Array<object>}
 */
export function listWidgetSurfaces() {
    return buildAllSurfaces();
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
    const prebuilt = loadPrebuiltBundle('widgets', slug, manifest, 'data-widget-css');
    if (prebuilt) return prebuilt;

    const importer = bundleBySlug.get(slug);

    if (!importer) {
        throw new Error(tSync('desktop.widgetNotFound', { slug }));
    }

    return importer();
}
