// Desktop app shortcuts, stored server-side via Setting (key desktop_icons) with no localStorage cache, following dockStore.
import { get, writable } from 'svelte/store';
import { warn } from '../lib/log.js';
import { arrangeAll, findFreeCell, firstFreeCell, gridMetrics } from '../lib/desktopIcons.js';

const ENDPOINT = '/api/desktop-icons';

// [{ slug, col, row }]; col counts from the screen's RIGHT edge (see lib/desktopIcons.js).
export const desktopIcons = writable([]);

// Selection is session state and is not persisted.
export const selectedIcons = writable(new Set());

export async function loadDesktopIcons() {
    try {
        const res = await fetch(ENDPOINT, { headers: { Accept: 'application/json' } });
        const data = await res.json();
        desktopIcons.set(Array.isArray(data.items) ? data.items : []);
    } catch (e) {
        warn('desktopIconStore', 'failed to load desktop icons', e);
    }
}

export async function saveDesktopIcons(items) {
    desktopIcons.set(items);

    try {
        await fetch(ENDPOINT, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ items }),
        });
    } catch (e) {
        // Save failed: the new arrangement still applies this session.
        warn('desktopIconStore', 'failed to save desktop icons', e);
    }
}

export function hasIcon(slug) {
    return get(desktopIcons).some((i) => i.slug === slug);
}

export function addIcon(slug, metrics) {
    const items = get(desktopIcons);
    if (items.some((i) => i.slug === slug)) return;

    saveDesktopIcons([...items, { slug, ...firstFreeCell(items, metrics) }]);
}

export function removeIcon(slug) {
    removeIcons([slug]);
}

export function removeIcons(slugs) {
    const gone = new Set(slugs);
    if (gone.size === 0) return;

    saveDesktopIcons(get(desktopIcons).filter((i) => !gone.has(i.slug)));
    selectedIcons.update((set) => new Set([...set].filter((slug) => !gone.has(slug))));
}

export function arrangeIcons(metrics) {
    saveDesktopIcons(arrangeAll(get(desktopIcons), metrics));
}

// Clamp on metrics change so icons never sit offscreen; clamped icons get the nearest free cell, and a write happens only if something moved.
export function clampIconsToGrid(metrics) {
    const items = get(desktopIcons);
    const taken = new Set();
    let changed = false;

    const next = items.map((item) => {
        const spot = findFreeCell(item, taken, metrics);
        taken.add(`${spot.col}:${spot.row}`);
        if (spot.col !== item.col || spot.row !== item.row) changed = true;

        return { ...item, ...spot };
    });

    if (changed) saveDesktopIcons(next);
}

export { gridMetrics };
