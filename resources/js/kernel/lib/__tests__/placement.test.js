// node --test — placement of layers opened at the cursor point.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { DEFAULT_MARGIN, clampToBounds, placeAtPoint } from '../placement.js';

const VP = { w: 1600, h: 802 };
const MENU = { width: 160, height: 137 };

const place = (x, y, box = MENU, viewport = VP) => placeAtPoint({ x, y, ...box, viewport });

test('point mid-screen -> position is unchanged', () => {
    const p = place(400, 300);
    assert.deepEqual([p.x, p.y], [400, 300]);
    assert.equal(p.maxHeight, null);
});

test('near right edge -> flips left of the click point instead of just shifting', () => {
    // Screen-edge case: click 30px from the bottom-right corner.
    const p = place(1570, 772);
    assert.equal(p.x, 1570 - MENU.width, 'dibuka ke kiri titik');
    assert.equal(p.y, 772 - MENU.height, 'dibuka ke atas titik');
});

test('flip result never leaves the viewport', () => {
    const p = place(1570, 772);
    assert.ok(p.x >= DEFAULT_MARGIN, `x=${p.x}`);
    assert.ok(p.y >= DEFAULT_MARGIN, `y=${p.y}`);
    assert.ok(p.x + MENU.width <= VP.w, `right=${p.x + MENU.width}`);
    assert.ok(p.y + MENU.height <= VP.h, `bottom=${p.y + MENU.height}`);
});

test('exactly at the fit limit -> stays in normal direction (no needless flip)', () => {
    const x = VP.w - MENU.width - DEFAULT_MARGIN;
    assert.equal(place(x, 100).x, x);
});

test('one pixel past the limit -> flips', () => {
    const x = VP.w - MENU.width - DEFAULT_MARGIN + 1;
    assert.equal(place(x, 100).x, x - MENU.width);
});

test('flip does not fit either (point near left but box too wide) -> clamps inside', () => {
    const box = { width: 900, height: 100 };
    const p = place(760, 100, box, { w: 1000, h: 800 });
    // Normal (760) overflows; flip (760-900 = -140) is off-screen -> clamp to 1000-900-8 = 92.
    assert.equal(p.x, 1000 - 900 - DEFAULT_MARGIN);
    assert.ok(p.x >= DEFAULT_MARGIN);
});

test('box larger than viewport -> pinned to start edge, not a negative coordinate', () => {
    const box = { width: 300, height: 1200 };
    const p = place(50, 50, box, { w: 200, h: 400 });
    assert.equal(p.x, DEFAULT_MARGIN);
    assert.equal(p.y, DEFAULT_MARGIN);
});

test('box taller than any side -> maxHeight is set so the consumer can scroll', () => {
    const box = { width: 160, height: 700 };
    const p = place(400, 400, box, { w: 1000, h: 600 });
    assert.equal(p.maxHeight, 600 - DEFAULT_MARGIN * 2);
});

test('maxHeight is null while the box fits on one side of the point', () => {
    // Space ABOVE the point (700-8=692) fits a 600 box though below has only 92 -> flip, no scroll.
    const box = { width: 160, height: 600 };
    const p = place(700, 700, box, { w: 1000, h: 800 });
    assert.equal(p.maxHeight, null);
    assert.equal(p.y, 100);
});

test('unmeasured box (0x0) -> point used as-is, no maxHeight', () => {
    const p = place(1570, 772, { width: 0, height: 0 });
    assert.deepEqual([p.x, p.y, p.maxHeight], [1570, 772, null]);
});

test('missing/zero viewport does not throw and yields no NaN', () => {
    const p = placeAtPoint({ x: 10, y: 10, ...MENU, viewport: undefined });
    assert.ok(Number.isFinite(p.x) && Number.isFinite(p.y));
});

test('negative point (off-screen) is still pulled inside the margin', () => {
    const p = place(-50, -50);
    assert.deepEqual([p.x, p.y], [DEFAULT_MARGIN, DEFAULT_MARGIN]);
});

// clampToBounds — DRAGGED boxes (FloatingPanel, PiP): no flip (jumping sides mid-drag feels like a bug), only never leave the screen.
const clampArgs = (x, y, box = { width: 240, height: 160 }, bounds = { w: 1600, h: 802 }) => ({
    x,
    y,
    ...box,
    bounds,
});

test('clampToBounds: inside bounds -> unchanged', () => {
    const p = clampToBounds(clampArgs(300, 200));
    assert.deepEqual([p.x, p.y], [300, 200]);
});

test('clampToBounds: dragged past bottom-right edge -> held, NOT flipped', () => {
    const p = clampToBounds(clampArgs(5000, 5000));
    assert.deepEqual([p.x, p.y], [1600 - 240 - DEFAULT_MARGIN, 802 - 160 - DEFAULT_MARGIN]);
});

test('clampToBounds: dragged past top-left edge -> held at margin', () => {
    const p = clampToBounds(clampArgs(-800, -800));
    assert.deepEqual([p.x, p.y], [DEFAULT_MARGIN, DEFAULT_MARGIN]);
});

test('clampToBounds: bounds smaller than box -> START edge is kept', () => {
    // The start edge holds the title and close button; keeping the end edge would hide what is needed to move/close it.
    const p = clampToBounds(clampArgs(400, 400, { width: 240, height: 160 }, { w: 100, h: 100 }));
    assert.deepEqual([p.x, p.y], [DEFAULT_MARGIN, DEFAULT_MARGIN]);
});

test('clampToBounds: bounds are not the viewport (FloatingPanel container)', () => {
    const p = clampToBounds(clampArgs(900, 900, { width: 320, height: 220 }, { w: 600, h: 400 }));
    assert.deepEqual([p.x, p.y], [600 - 320 - DEFAULT_MARGIN, 400 - 220 - DEFAULT_MARGIN]);
});

test('clampToBounds: missing bounds does not throw and yields no NaN', () => {
    const p = clampToBounds({ x: 10, y: 10, width: 100, height: 100, bounds: undefined });
    assert.ok(Number.isFinite(p.x) && Number.isFinite(p.y));
});
