import { writable } from 'svelte/store';
import { warn } from '../lib/log.js';

// Dock state is stored server-side via Setting (dock_order & dock_hidden), not localStorage, so it is consistent across browsers; this store is an in-memory cache.
export const dockOrder = writable([]);

// Slugs REMOVED by the user from the rail; opt-out so newly installed plugins appear without extra steps.
export const dockHidden = writable([]);

const ENDPOINT = '/api/dock-order';

export async function loadDock() {
    try {
        const res = await fetch(ENDPOINT);
        const data = await res.json();
        dockOrder.set(data.order ?? []);
        dockHidden.set(data.hidden ?? []);
    } catch (e) {
        // On fetch failure the dock keeps the default order (as from /api/plugins); only the reorder is not restored.
        warn('dockStore', 'failed to load dock state', e);
    }
}

export async function saveDockOrder(order) {
    dockOrder.set(order);
    await put({ order }, 'failed to save dock order');
}

export async function saveDockHidden(hidden) {
    dockHidden.set(hidden);
    await put({ hidden }, 'failed to save hidden dock list');
}

// PUT sends ONLY changed fields; the controller writes per field so reorder does not clear the hidden list.
async function put(payload, message) {
    try {
        await fetch(ENDPOINT, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify(payload),
        });
    } catch (e) {
        // Save failure: the new value stays for this session but is not persisted; not fatal for UX.
        warn('dockStore', message, e);
    }
}

// Orders `apps` by the stored `order` slugs; apps missing from `order` go last, stale slugs vanish, duplicate slugs dedupe (first wins) so keyed {#each} in Desktop.svelte never gets duplicate keys.
export function orderApps(apps, order) {
    const bySlug = new Map(apps.map((app) => [app.slug, app]));
    const knownSlugs = new Set();
    const known = [];
    for (const slug of order) {
        if (knownSlugs.has(slug)) continue;
        const app = bySlug.get(slug);
        if (!app) continue;
        knownSlugs.add(slug);
        known.push(app);
    }
    const rest = apps.filter((app) => !knownSlugs.has(app.slug));
    return [...known, ...rest];
}
