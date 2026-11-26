// node --test: window position clamp rules.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { CASCADE_MAX, CASCADE_STEP, MIN_VISIBLE, TITLEBAR_GRIP, centerWindows, clampInside, clampPosition } from '../windowGeometry.js';

const VW = 1600;
const VH = 800;
const win = (x, y, width = 600, height = 400) => ({ x, y, width, height });

test('clampPosition: window inside the screen is unchanged', () => {
    const p = clampPosition(win(100, 80), VW, VH);
    assert.deepEqual([p.x, p.y], [100, 80]);
});

test('clampPosition: may exit left, but MIN_VISIBLE px of titlebar stays visible', () => {
    const p = clampPosition(win(-5000, 80), VW, VH);
    assert.equal(p.x, MIN_VISIBLE - 600);
    assert.equal(p.x + 600, MIN_VISIBLE);
});

test('clampPosition: may exit right, but MIN_VISIBLE px stays visible', () => {
    const p = clampPosition(win(5000, 80), VW, VH);
    assert.equal(p.x, VW - MIN_VISIBLE);
});

test('clampPosition: y is never < 0 and the titlebar stays reachable at the bottom', () => {
    assert.equal(clampPosition(win(100, -50), VW, VH).y, 0);
    assert.equal(clampPosition(win(100, 5000), VW, VH).y, VH - TITLEBAR_GRIP);
});

test('clampPosition: size is unchanged', () => {
    const p = clampPosition(win(-9999, 9999, 700, 500), VW, VH);
    assert.deepEqual([p.width, p.height], [700, 500]);
});

test('clampInside: whole window is forced inside the screen', () => {
    const a = clampInside(win(-50, -50), VW, VH);
    assert.deepEqual([a.x, a.y], [0, 0]);
    const b = clampInside(win(5000, 5000), VW, VH);
    assert.deepEqual([b.x, b.y], [VW - 600, VH - 400]);
});

test('clampInside: window larger than screen → top-left corner stays visible', () => {
    const p = clampInside(win(300, 300, 2000, 1000), VW, VH);
    assert.deepEqual([p.x, p.y], [0, 0]);
});

test('centerWindows: a single off-screen window comes back to the centre', () => {
    const [w] = centerWindows([{ id: 'a', x: -500, y: 10, width: 600, height: 400, zIndex: 1, mode: 'normal' }], VW, VH);
    assert.deepEqual([w.x, w.y], [(VW - 600) / 2, (VH - 400) / 2]);
});

test('centerWindows: several windows cascade in z-order around the centre', () => {
    const list = [
        { id: 'top', x: 0, y: 0, width: 600, height: 400, zIndex: 5 },
        { id: 'bottom', x: 0, y: 0, width: 600, height: 400, zIndex: 2 },
    ];
    const byId = Object.fromEntries(centerWindows(list, VW, VH).map((w) => [w.id, w]));
    assert.equal(byId.top.x - byId.bottom.x, CASCADE_STEP);
    assert.equal(byId.top.y - byId.bottom.y, CASCADE_STEP);
    assert.equal(byId.bottom.x + CASCADE_STEP / 2, (VW - 600) / 2);
});

test('centerWindows: minimized, zoomed and full-screen windows are left alone', () => {
    const list = [
        { id: 'min', x: -900, y: 0, width: 600, height: 400, zIndex: 1, minimized: true },
        { id: 'zoom', x: 88, y: 0, width: 1500, height: 800, zIndex: 2, mode: 'zoom' },
        { id: 'fs', x: 0, y: 0, width: 1600, height: 800, zIndex: 3, mode: 'fullscreen' },
    ];
    assert.deepEqual(centerWindows(list, VW, VH), list);
});

test('centerWindows: a window larger than the viewport keeps its top-left corner visible', () => {
    const [w] = centerWindows([{ id: 'big', x: -300, y: -300, width: 2000, height: 1200, zIndex: 1 }], VW, VH);
    assert.deepEqual([w.x, w.y], [0, 0]);
});

test('centerWindows: centres in the area right of the dock and never under it', () => {
    const [w] = centerWindows([{ id: 'a', x: 0, y: 0, width: 600, height: 400, zIndex: 1 }], VW, VH, 88);
    assert.equal(w.x, 88 + (VW - 88 - 600) / 2);
    const [wide] = centerWindows([{ id: 'b', x: 0, y: 0, width: 1510, height: 400, zIndex: 1 }], VW, VH, 88);
    assert.ok(wide.x >= 88);
});

test('centerWindows: a window wider than the area right of the dock sits flush right', () => {
    const [w] = centerWindows([{ id: 'c', x: 0, y: 0, width: 1550, height: 400, zIndex: 1 }], VW, VH, 88);
    assert.equal(w.x, VW - 1550);
});

test('centerWindows: the cascade wraps after CASCADE_MAX windows', () => {
    const list = Array.from({ length: CASCADE_MAX + 1 }, (_, i) => ({ id: `w${i}`, x: 0, y: 0, width: 400, height: 300, zIndex: i }));
    const out = centerWindows(list, VW, VH);
    assert.equal(out[CASCADE_MAX].x, out[0].x);
});
