// Pure Launchpad logic — categories, search, grid navigation; kept apart from the Svelte component so `node --test` can cover it.

import { resolveDescription } from './packageText.js';

// `key` = manifest.json `category` value, `label` = tab text; order = tab order.
export const CATEGORIES = [
    { key: 'productivity', label: 'Productivity' },
    { key: 'development', label: 'Development' },
    { key: 'communication', label: 'Communication' },
    { key: 'marketplace', label: 'Marketplace' },
    { key: 'system', label: 'System' },
    { key: 'other', label: 'Other' },
];

export const ALL_CATEGORY = { key: 'all', label: 'All' };

const KNOWN = new Set(CATEGORIES.map((c) => c.key));

/** App category; unknown or missing manifest values fall back to 'other' (plugins come from third-party zips, do not tighten). */
export function categoryOf(app) {
    const key = typeof app?.category === 'string' ? app.category.trim().toLowerCase() : '';
    return KNOWN.has(key) ? key : 'other';
}

/** Tabs worth showing: 'All' + filled categories; callers may hide them when length <= 2. */
export function availableCategories(apps) {
    const filled = new Set((apps ?? []).map(categoryOf));
    return [ALL_CATEGORY, ...CATEGORIES.filter((c) => filled.has(c.key))];
}

// Match rank: lower sorts first; -1 = no match.
function rank(app, q, activeLocale) {
    const name = String(app?.name ?? '').toLowerCase();
    const slug = String(app?.slug ?? '').toLowerCase();
    const desc = String(resolveDescription(app, slug, activeLocale) ?? '').toLowerCase();

    if (name.startsWith(q) || slug.startsWith(q)) return 0;
    if (name.includes(q) || slug.includes(q)) return 1;
    if (desc.includes(q)) return 2;
    return -1;
}

/**
 * Filter + sort apps. Empty query keeps input order (already `orderApps()` order, same as the dock).
 * With a query: name-prefix > name-substring > description, then shortest name wins (so 'mark' puts
 * DMarket above DMarket Governance), then input order as the last tiebreak.
 * @param {string} [activeLocale] locale used to resolve a localised `manifest.description` (see packageText.js); defaults to 'en'.
 */
export function filterApps(apps, query, categoryKey = 'all', activeLocale) {
    const list = apps ?? [];
    const inCategory =
        !categoryKey || categoryKey === 'all' ? list : list.filter((app) => categoryOf(app) === categoryKey);

    const q = String(query ?? '').trim().toLowerCase();
    if (!q) return inCategory.slice();

    return inCategory
        .map((app, i) => ({ app, i, r: rank(app, q, activeLocale), len: String(app?.name ?? '').length }))
        .filter((x) => x.r >= 0)
        .sort((a, b) => a.r - b.r || a.len - b.len || a.i - b.i)
        .map((x) => x.app);
}

/** Next selection index for arrow navigation in a `cols`-column grid; clamps at the edges (no wrap) and returns `index` for non-navigation keys. */
export function moveSelection(index, key, cols, total) {
    if (total <= 0) return -1;
    const c = Math.max(1, cols | 0);
    // index -1 (no selection) → any navigation key selects the first item.
    if (index < 0) return key === 'End' ? total - 1 : 0;

    const clamp = (i) => Math.min(total - 1, Math.max(0, i));

    switch (key) {
        case 'ArrowRight':
            return clamp(index + 1);
        case 'ArrowLeft':
            return clamp(index - 1);
        case 'ArrowDown':
            // Already on the last row → stay (clamping to the last item would shift the cursor sideways).
            return index + c > total - 1 ? index : index + c;
        case 'ArrowUp':
            return index - c < 0 ? index : index - c;
        case 'Home':
            return 0;
        case 'End':
            return total - 1;
        default:
            return index;
    }
}

/** Keys handled by `moveSelection` — callers use this for `preventDefault`. */
export function isGridNavKey(key) {
    return ['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp', 'Home', 'End'].includes(key);
}

/**
 * Whether this navigation key belongs to the TEXT CARET in the search field rather than the grid.
 * Focus stays in the field while arrows move the grid highlight: text wins while the caret still has
 * text to traverse in that direction, the grid takes over at the edge. Up/Down never belong to text.
 * @param {string} key
 * @param {{selectionStart:number|null, selectionEnd:number|null, length:number}|null} caret null = focus not in the text field.
 */
export function caretOwnsKey(key, caret) {
    if (!caret) return false;
    const start = caret.selectionStart ?? 0;
    const end = caret.selectionEnd ?? start;
    // Selected text → let any key handle that selection first.
    if (start !== end) return key === 'ArrowLeft' || key === 'ArrowRight' || key === 'Home' || key === 'End';
    if (key === 'ArrowLeft' || key === 'Home') return start > 0;
    if (key === 'ArrowRight' || key === 'End') return end < caret.length;
    return false;
}
