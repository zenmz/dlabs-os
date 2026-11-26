// Shared prebuilt asset & catalog loader for runtime-installed plugins and widgets.
import { registerCatalogLoader } from '../lib/i18n/index.js';

/**
 * Registers lazy JSON catalog fetchers for a prebuilt package manifest.
 * Packages without explicit `i18n.available` still probe `en.json` and treat 404 as an empty catalog.
 */
export function registerPrebuiltCatalogLoaders(kind, slug, manifest) {
    const declared = Array.isArray(manifest?.i18n?.available);
    const available = declared ? manifest.i18n.available : ['en'];
    for (const code of available) {
        registerCatalogLoader(slug, code, () =>
            fetch(`/api/${kind}/${slug}/frontend/lang/${code}.json`).then((r) => {
                if (r.status === 404 && !declared) return {};
                if (!r.ok) throw new Error(`Catalog ${code} not found for ${slug}`);
                return r.json();
            })
        );
    }
}

/**
 * Dynamically imports a package's prebuilt ES module bundle and injects its optional stylesheet once.
 * Returns `null` when the manifest does not advertise a prebuilt dist/bundle URL.
 */
export function loadPrebuiltBundle(kind, slug, manifest, cssAttr) {
    if (!manifest?.frontend?.dist && !manifest?.bundle_url) return null;

    const rawDist = manifest.bundle_url ?? (manifest.frontend?.dist ? `/api/${kind}/${slug}/frontend/${manifest.frontend.dist.replace(/^frontend\//, '')}` : null);
    const rawCss = manifest.css_url ?? (manifest.frontend?.css ? `/api/${kind}/${slug}/frontend/${manifest.frontend.css.replace(/^frontend\//, '')}` : null);

    if (typeof document !== 'undefined' && rawCss && !document.querySelector(`link[${cssAttr}="${slug}"]`)) {
        const link = document.createElement('link');
        link.rel = 'stylesheet';
        link.href = rawCss;
        link.setAttribute(cssAttr, slug);
        document.head.appendChild(link);
    }

    return rawDist ? import(/* @vite-ignore */ rawDist) : null;
}
