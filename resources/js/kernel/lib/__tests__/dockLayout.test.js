// node --test: dock rail placement.
// Guards two silent defects: the rail giving up to scroll while a second column fits, and Y-only drag-reorder landing in the wrong slot across two columns.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import {
    DOCK_GAP_MAX,
    DOCK_GAP_MIN,
    DOCK_ICON_MAX,
    DOCK_ICON_MIN,
    computeDockLayout,
    insertionIndex,
} from '../dockLayout.js';

const layout = (appCount, available, hasSystem = true) =>
    computeDockLayout({ appCount, hasSystem, available });

test('roomy: max size, one column, no scroll', () => {
    const l = layout(5, 900);
    assert.deepEqual(l, { icon: DOCK_ICON_MAX, gap: DOCK_GAP_MAX, cols: 1, scroll: false });
});

test('slightly tight: SHRINK first, do not split into two columns', () => {
    // 15 apps on an ~800px viewport still fit one column if icons shrink; no second column yet.
    const l = layout(15, 760);
    assert.equal(l.cols, 1);
    assert.equal(l.scroll, false);
    assert.ok(l.icon < DOCK_ICON_MAX, `icon must shrink, got ${l.icon}`);
    assert.ok(l.icon >= DOCK_ICON_MIN);
});

test('one column impossible even at minimum: split into two columns, still no scroll', () => {
    // 22 apps @ 32px + 6px gap exceed 800px in one column but fit in two.
    const l = layout(22, 800);
    assert.equal(l.cols, 2);
    assert.equal(l.scroll, false);
});

test('two columns not enough either: lock to minimum + scroll', () => {
    const l = layout(120, 600);
    assert.deepEqual(l, { icon: DOCK_ICON_MIN, gap: DOCK_GAP_MIN, cols: 2, scroll: true });
});

test('second column uses full size again when it fits', () => {
    // Once split into two columns the needed height halves, so icons may grow back instead of staying small.
    const l = layout(30, 900);
    assert.equal(l.cols, 2);
    assert.ok(l.icon > DOCK_ICON_MIN, `icon must not hit the minimum, got ${l.icon}`);
});

test('empty dock: default size, no division by zero', () => {
    const l = layout(0, 800);
    assert.deepEqual(l, { icon: DOCK_ICON_MAX, gap: DOCK_GAP_MAX, cols: 1, scroll: false });
});

test('without DSystem needs less room than with DSystem', () => {
    const withSystem = layout(20, 700, true);
    const without = layout(20, 700, false);
    assert.ok(
        without.icon >= withSystem.icon,
        'the DSystem row must be counted, not ignored'
    );
});


// One column: 4 items of 48px, gap 12px, starting at y=100.
const oneCol = Array.from({ length: 4 }, (_, i) => ({
    left: 20,
    top: 100 + i * 60,
    width: 48,
    height: 48,
}));

test('one column: pointer above all items → insert at start', () => {
    assert.equal(insertionIndex(oneCol, { x: 44, y: 90 }), 0);
});

test('one column: pointer below all items → insert at end', () => {
    assert.equal(insertionIndex(oneCol, { x: 44, y: 400 }), oneCol.length);
});

test('one column: pointer between items 2 and 3 → insert at index 2', () => {
    assert.equal(insertionIndex(oneCol, { x: 44, y: 215 }), 2);
});

// Two columns, reading order: (0,0) (1,0) / (0,1) (1,1) / (0,2) (1,2).
const twoCol = [0, 1, 2].flatMap((row) =>
    [0, 1].map((col) => ({
        left: 20 + col * 60,
        top: 100 + row * 60,
        width: 48,
        height: 48,
    }))
);

test('two columns: pointer left of the first item in row 2 → insert before it', () => {
    // Row 2 = index 2 & 3; the pointer is level with both, left of them.
    assert.equal(insertionIndex(twoCol, { x: 25, y: 184 }), 2);
});

test('two columns: pointer RIGHT of column 1 in row 2 → insert at index 3, not 2', () => {
    // A Y-only comparator cannot tell these apart: same y, only x separates slot 2 from slot 3.
    assert.equal(insertionIndex(twoCol, { x: 75, y: 184 }), 3);
});

test('two columns: pointer right of column 2 in last row → insert at end', () => {
    assert.equal(insertionIndex(twoCol, { x: 130, y: 304 }), twoCol.length);
});

test('empty list (the only item is being dragged) → index 0', () => {
    assert.equal(insertionIndex([], { x: 44, y: 200 }), 0);
});
