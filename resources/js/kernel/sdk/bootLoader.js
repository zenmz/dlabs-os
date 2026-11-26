// Runs `frontend/boot.js` of packages that declare "boot": true, so they can listen while their window is closed.
import { get } from 'svelte/store';
import { ensureCatalog, locale } from '@dlabsos/i18n';
import { license } from '../license/client.js';
import { gateOrNull } from '../license/gateManifest.js';
import { CORE_PRODUCT_ID, surfacesBlockedByCoreGate } from '../license/restrictedShell.js';
import { buildCtx } from './buildCtx.js';
import { grantsFor } from './capabilities.js';

const manifests = import.meta.glob('../../../../{plugins,widgets}/*/manifest.json', { eager: true });
const boots = import.meta.glob('../../../../{plugins,widgets}/*/frontend/boot.js');

const started = new Map();

function packages() {
    const list = [];
    for (const [path, mod] of Object.entries(manifests)) {
        const manifest = mod?.default ?? mod;
        const [, kind, folder] = path.match(/\/(plugins|widgets)\/([^/]+)\/manifest\.json$/) ?? [];
        const importer = boots[`../../../../${kind}/${folder}/frontend/boot.js`];
        if (manifest?.slug && importer && manifest.boot === true) list.push({ manifest, kind, importer });
    }
    return list;
}

async function allowed({ manifest }) {
    if (!grantsFor(manifest).has('background')) {
        console.warn(`[boot] ${manifest.slug} sets "boot" without the "background" permission.`);
        return false;
    }
    return (await gateOrNull(manifest.license)) === null;
}

export async function initPackageBoot() {
    const candidates = packages();
    const blocked = await surfacesBlockedByCoreGate(candidates.map((p) => p.manifest.slug), async () => (await license.require(CORE_PRODUCT_ID)).allowed);

    await Promise.all(candidates.map(async (pkg) => {
        const { slug } = pkg.manifest;
        if (started.has(slug) || blocked.has(slug)) return;
        try {
            if (!(await allowed(pkg))) return;
            const [mod] = await Promise.all([pkg.importer(), ensureCatalog(slug, get(locale))]);
            const ctx = buildCtx({
                slug,
                kind: 'boot',
                dialogKey: `boot:${slug}`,
                apiBase: pkg.kind === 'plugins' ? `/api/plugins/${slug}` : (pkg.manifest.apiBase ?? null),
                manifest: pkg.manifest,
            });
            started.set(slug, (await mod.boot?.(ctx)) ?? null);
        } catch (err) {
            console.error(`[boot] ${slug} failed to start`, err);
        }
    }));
}
