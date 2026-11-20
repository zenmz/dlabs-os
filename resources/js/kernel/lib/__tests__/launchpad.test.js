// node --test — Launchpad logic: unknown categories, search ranking and grid arrow navigation (failures there are silent).
import { test } from 'node:test';
import assert from 'node:assert/strict';

import {
    ALL_CATEGORY,
    CATEGORIES,
    availableCategories,
    caretOwnsKey,
    categoryOf,
    filterApps,
    isGridNavKey,
    moveSelection,
} from '../launchpad.js';

const app = (slug, name, category, description = '') => ({ slug, name, category, description });

const APPS = [
    app('dcode', 'DCode', 'development', 'Code editor & terminal'),
    app('dchat', 'DChat', 'communication', 'Encrypted P2P messages'),
    app('dproject', 'DProject', 'productivity', 'Project and module management'),
    app('dmarket', 'DMarket', 'marketplace', 'Storefront & license purchases'),
    app('dsystem', 'DSystem', 'system', 'System settings'),
];

test('categoryOf: known value passes through unchanged', () => {
    assert.equal(categoryOf({ category: 'development' }), 'development');
    assert.equal(categoryOf({ category: 'system' }), 'system');
});

test('categoryOf: normalises whitespace and case', () => {
    assert.equal(categoryOf({ category: '  Development ' }), 'development');
});

test('categoryOf: unknown / missing / non-string category → other', () => {
    assert.equal(categoryOf({ category: 'finance' }), 'other');
    assert.equal(categoryOf({}), 'other');
    assert.equal(categoryOf({ category: 42 }), 'other');
    assert.equal(categoryOf(null), 'other');
});

test('availableCategories: only filled categories, "All" always first', () => {
    const keys = availableCategories(APPS).map((c) => c.key);
    assert.equal(keys[0], ALL_CATEGORY.key);
    assert.ok(!keys.includes('other'), 'empty category must not appear');
    assert.deepEqual(
        keys.slice(1),
        CATEGORIES.filter((c) => c.key !== 'other').map((c) => c.key),
        'tab order follows CATEGORIES, not app order'
    );
});

test('availableCategories: app without category shows the Other tab', () => {
    const keys = availableCategories([app('x', 'X', undefined)]).map((c) => c.key);
    assert.deepEqual(keys, ['all', 'other']);
});

test('availableCategories: empty list → only "All"', () => {
    assert.deepEqual(availableCategories([]).map((c) => c.key), ['all']);
    assert.deepEqual(availableCategories(undefined).map((c) => c.key), ['all']);
});

test('filterApps: empty query keeps input order (dock order)', () => {
    const out = filterApps(APPS, '', 'all');
    assert.deepEqual(out.map((a) => a.slug), APPS.map((a) => a.slug));
});

test('filterApps: empty query does NOT return the same array (safe for callers to mutate)', () => {
    const out = filterApps(APPS, '');
    assert.notEqual(out, APPS);
});

test('filterApps: category filters', () => {
    assert.deepEqual(filterApps(APPS, '', 'communication').map((a) => a.slug), ['dchat']);
});

test('filterApps: name search is case-insensitive', () => {
    assert.deepEqual(filterApps(APPS, 'dCoDe').map((a) => a.slug), ['dcode']);
});

test('filterApps: also matches via description', () => {
    assert.deepEqual(filterApps(APPS, 'encrypted').map((a) => a.slug), ['dchat']);
});

test('filterApps: name prefix beats substring, substring beats description', () => {
    const list = [
        app('zzz', 'Zeta', 'other', 'has the word market in description'),
        app('submarket', 'Submarket', 'other', ''),
        app('dmarket', 'DMarket', 'marketplace', ''),
    ];
    // 'mark' is only a substring of the first two names; 'dmark' is a prefix of DMarket. Rank: prefix → substring → description.
    assert.deepEqual(
        filterApps(list, 'mark').map((a) => a.slug),
        ['dmarket', 'submarket', 'zzz'],
        'same rank (substring) → shortest name wins; description always last'
    );
    assert.deepEqual(
        filterApps(list, 'dmark').map((a) => a.slug),
        ['dmarket'],
        'name/slug prefix'
    );
});

test('filterApps: same rank → shortest name wins', () => {
    // 'mark' used to put "DMarket Governance" above "DMarket" via dock order, so Enter opened the least specific app.
    const list = [
        app('gov', 'DMarket Governance', 'marketplace'),
        app('dmarket', 'DMarket', 'marketplace'),
        app('ops', 'DMarket Ops', 'marketplace'),
    ];
    assert.deepEqual(filterApps(list, 'dmarket').map((a) => a.slug), ['dmarket', 'ops', 'gov']);
});

test('filterApps: same length → input order is the last tiebreak (deterministic sort)', () => {
    const list = [app('b', 'Beta app', 'other'), app('a', 'Zeta app', 'other')];
    assert.deepEqual(filterApps(list, 'app').map((a) => a.slug), ['b', 'a']);
});

test('filterApps: query + category together', () => {
    assert.deepEqual(filterApps(APPS, 'd', 'system').map((a) => a.slug), ['dsystem']);
});

test('filterApps: no match → empty array', () => {
    assert.deepEqual(filterApps(APPS, 'nomatch'), []);
});

test('moveSelection: left/right clamp at the list edges', () => {
    assert.equal(moveSelection(0, 'ArrowRight', 4, 5), 1);
    assert.equal(moveSelection(4, 'ArrowRight', 4, 5), 4);
    assert.equal(moveSelection(0, 'ArrowLeft', 4, 5), 0);
});

test('moveSelection: down/up jump one row', () => {
    assert.equal(moveSelection(0, 'ArrowDown', 4, 10), 4);
    assert.equal(moveSelection(5, 'ArrowUp', 4, 10), 1);
});

test('moveSelection: on the first row, ArrowUp stays put', () => {
    assert.equal(moveSelection(2, 'ArrowUp', 4, 10), 2);
});

test('moveSelection: partial last row — ArrowDown does not jump to a missing index', () => {
    // 4 columns, 6 items: the second row only holds indexes 4 and 5.
    assert.equal(moveSelection(1, 'ArrowDown', 4, 6), 5);
    assert.equal(moveSelection(2, 'ArrowDown', 4, 6), 2, 'column 3 has no counterpart on the lower row → stays');
    assert.equal(moveSelection(5, 'ArrowDown', 4, 6), 5);
});

test('moveSelection: no selection (-1) → navigation key selects the first item', () => {
    assert.equal(moveSelection(-1, 'ArrowDown', 4, 6), 0);
    assert.equal(moveSelection(-1, 'ArrowRight', 4, 6), 0);
    assert.equal(moveSelection(-1, 'End', 4, 6), 5);
});

test('moveSelection: Home/End go to the list ends', () => {
    assert.equal(moveSelection(3, 'Home', 4, 9), 0);
    assert.equal(moveSelection(3, 'End', 4, 9), 8);
});

test('moveSelection: empty list → -1 (nothing to select)', () => {
    assert.equal(moveSelection(0, 'ArrowDown', 4, 0), -1);
});

test('moveSelection: cols 0/NaN treated as 1 column, not a zero divisor', () => {
    assert.equal(moveSelection(0, 'ArrowDown', 0, 3), 1);
    assert.equal(moveSelection(0, 'ArrowDown', NaN, 3), 1);
});

test('moveSelection: other keys do not move the selection', () => {
    assert.equal(moveSelection(2, 'a', 4, 9), 2);
    assert.equal(moveSelection(2, 'Enter', 4, 9), 2);
});

test('isGridNavKey: only navigation keys', () => {
    for (const k of ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Home', 'End']) {
        assert.ok(isGridNavKey(k), k);
    }
    for (const k of ['Enter', 'Escape', 'a', ' ']) {
        assert.ok(!isGridNavKey(k), k);
    }
});

// caretOwnsKey splits keys between the text caret and the grid; the naive "any query → ←/→ belong to text" rule killed ←/→ while typing.
const caret = (start, end, length) => ({ selectionStart: start, selectionEnd: end, length });

test('caretOwnsKey: focus not in the text field → all keys belong to the grid', () => {
    for (const k of ['ArrowLeft', 'ArrowRight', 'Home', 'End', 'ArrowUp', 'ArrowDown']) {
        assert.equal(caretOwnsKey(k, null), false, k);
    }
});

test('caretOwnsKey: caret at the right end → ArrowRight/End belong to the grid', () => {
    const c = caret(4, 4, 4);
    assert.equal(caretOwnsKey('ArrowRight', c), false);
    assert.equal(caretOwnsKey('End', c), false);
    assert.equal(caretOwnsKey('ArrowLeft', c), true, 'text remains on the left');
    assert.equal(caretOwnsKey('Home', c), true);
});

test('caretOwnsKey: caret at the left end → ArrowLeft/Home belong to the grid', () => {
    const c = caret(0, 0, 4);
    assert.equal(caretOwnsKey('ArrowLeft', c), false);
    assert.equal(caretOwnsKey('Home', c), false);
    assert.equal(caretOwnsKey('ArrowRight', c), true);
});

test('caretOwnsKey: empty field → no text to traverse, all keys belong to the grid', () => {
    const c = caret(0, 0, 0);
    for (const k of ['ArrowLeft', 'ArrowRight', 'Home', 'End']) {
        assert.equal(caretOwnsKey(k, c), false, k);
    }
});

test('caretOwnsKey: selected text → horizontal keys belong to the text', () => {
    const c = caret(0, 4, 4);
    assert.equal(caretOwnsKey('ArrowLeft', c), true);
    assert.equal(caretOwnsKey('ArrowRight', c), true);
    assert.equal(caretOwnsKey('Home', c), true);
    assert.equal(caretOwnsKey('End', c), true);
});

test('caretOwnsKey: ↑/↓ never belong to text (single-line field)', () => {
    for (const c of [caret(0, 0, 4), caret(2, 2, 4), caret(0, 4, 4)]) {
        assert.equal(caretOwnsKey('ArrowUp', c), false);
        assert.equal(caretOwnsKey('ArrowDown', c), false);
    }
});
