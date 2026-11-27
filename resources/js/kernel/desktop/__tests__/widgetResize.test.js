// node --test: widget resize stops at neighbours and never moves the widget.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { clampResizeBox } from '../widgetLayoutStore.js';

const box = (col, row, colSpan, rowSpan) => ({ col, row, colSpan, rowSpan });

test('clampResizeBox: free space grows to the target', () => {
    const r = clampResizeBox(box(10, 2, 4, 3), { colSpan: 6, rowSpan: 5 });
    assert.deepEqual(r, box(10, 2, 6, 5));
});

test('clampResizeBox: east edge stops right before a neighbour', () => {
    const r = clampResizeBox(box(10, 2, 4, 3), { colSpan: 8, rowSpan: 3 }, {}, [box(16, 0, 4, 6)]);
    assert.deepEqual(r, box(10, 2, 6, 3));
});

test('clampResizeBox: west (top-left) handle stops at a neighbour and keeps the right/bottom edges fixed', () => {
    const start = box(10, 6, 4, 3);
    const r = clampResizeBox(start, { colSpan: 9, rowSpan: 7 }, { west: true, north: true }, [box(4, 6, 3, 3), box(10, 0, 4, 3)]);
    assert.deepEqual(r, box(7, 3, 7, 6));
    assert.equal(r.col + r.colSpan, start.col + start.colSpan);
    assert.equal(r.row + r.rowSpan, start.row + start.rowSpan);
});

test('clampResizeBox: bottom-left handle blocked on both axes keeps the start box', () => {
    const start = box(10, 2, 4, 3);
    const r = clampResizeBox(start, { colSpan: 6, rowSpan: 5 }, { west: true }, [box(9, 0, 1, 14), box(0, 5, 24, 2)]);
    assert.deepEqual(r, start);
});

test('clampResizeBox: shrinking is never blocked', () => {
    const r = clampResizeBox(box(10, 2, 6, 5), { colSpan: 4, rowSpan: 3 }, { west: true, north: true }, [box(9, 0, 1, 14)]);
    assert.deepEqual(r, box(12, 4, 4, 3));
});

test('clampResizeBox: a neighbour overlapping from the start is not a wall', () => {
    const r = clampResizeBox(box(10, 2, 4, 3), { colSpan: 6, rowSpan: 3 }, {}, [box(12, 2, 2, 2)]);
    assert.deepEqual(r, box(10, 2, 6, 3));
});
