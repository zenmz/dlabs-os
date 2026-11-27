// node --test — column width clamp shared by Sidebar and ListPane.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { clampWidth, createColumnResize } from '../columnResize.js';

test('clampWidth adds the drag delta and rounds', () => {
    assert.equal(clampWidth(200, 33.6, 160, 520), 234);
});

test('clampWidth keeps the width inside min and max', () => {
    assert.equal(clampWidth(200, -100, 160, 520), 160);
    assert.equal(clampWidth(500, 100, 160, 520), 520);
});

test('onReset hands null back so the stylesheet default applies', () => {
    const seen = [];
    const resize = createColumnResize(() => ({ key: '', min: 160, max: 520 }), (w) => seen.push(w));
    resize.onReset();
    assert.deepEqual(seen, [null]);
});
