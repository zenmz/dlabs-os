// <Sidebar> widths stored server-side via Setting (sidebar_widths), shape { [key]: px } keyed by plugin slug.
// Lives in kernel/lib/ so @dlabsos/ui avoids the desktop layer and the cache stays one shared instance.

import { warn } from './log.js';

const ENDPOINT = '/api/sidebar-widths';
const SAVE_DEBOUNCE_MS = 400;

let widths = {};
let loadPromise = null;
let loaded = false;
let saveTimer = null;

// One GET for the whole desktop; later callers await the same promise
export function loadSidebarWidths() {
    if (!loadPromise) {
        loadPromise = (async () => {
            try {
                const res = await fetch(ENDPOINT, { headers: { Accept: 'application/json' } });
                const data = await res.json();
                if (data && typeof data.widths === 'object' && data.widths !== null) {
                    widths = data.widths;
                }
            } catch (e) {
                // Fetch failed (e.g. offline): default width, non-fatal
                warn('sidebarWidth', 'failed to load sidebar width', e);
            }
            loaded = true;
        })();
    }

    return loadPromise;
}

export function getSidebarWidth(key) {
    const value = widths[key];

    return Number.isFinite(value) ? value : null;
}

// Called at commit points (pointerup / reset); debounce is a safety net, and PUT always sends the full object
export function saveSidebarWidth(key, px) {
    if (!key) return;

    widths = { ...widths, [key]: px };

    // Don't write before the first GET finishes, or defaults overwrite stored widths
    if (!loaded) return;

    clearTimeout(saveTimer);
    saveTimer = setTimeout(flush, SAVE_DEBOUNCE_MS);
}

// Forget a key's override (double-click handle resets to default)
export function resetSidebarWidth(key) {
    if (!key || !(key in widths)) return;

    const next = { ...widths };
    delete next[key];
    widths = next;

    if (!loaded) return;

    clearTimeout(saveTimer);
    saveTimer = setTimeout(flush, SAVE_DEBOUNCE_MS);
}

async function flush() {
    try {
        await fetch(ENDPOINT, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ widths }),
        });
    } catch (e) {
        // Save failed: the new width still applies this session
        warn('sidebarWidth', 'failed to save sidebar width', e);
    }
}
