// node --test — aturan clamp posisi window.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { MIN_VISIBLE, TITLEBAR_GRIP, clampInside, clampPosition } from '../windowGeometry.js';

const VW = 1600;
const VH = 800;
const win = (x, y, width = 600, height = 400) => ({ x, y, width, height });

test('clampPosition: window di dalam layar tidak berubah', () => {
    const p = clampPosition(win(100, 80), VW, VH);
    assert.deepEqual([p.x, p.y], [100, 80]);
});

test('clampPosition: boleh keluar kiri, tapi MIN_VISIBLE px titlebar tetap terlihat', () => {
    const p = clampPosition(win(-5000, 80), VW, VH);
    assert.equal(p.x, MIN_VISIBLE - 600);
    assert.equal(p.x + 600, MIN_VISIBLE);
});

test('clampPosition: boleh keluar kanan, tapi MIN_VISIBLE px tetap terlihat', () => {
    const p = clampPosition(win(5000, 80), VW, VH);
    assert.equal(p.x, VW - MIN_VISIBLE);
});

test('clampPosition: y tak pernah < 0 dan titlebar tetap teraih di bawah', () => {
    assert.equal(clampPosition(win(100, -50), VW, VH).y, 0);
    assert.equal(clampPosition(win(100, 5000), VW, VH).y, VH - TITLEBAR_GRIP);
});

test('clampPosition: ukuran tidak diubah', () => {
    const p = clampPosition(win(-9999, 9999, 700, 500), VW, VH);
    assert.deepEqual([p.width, p.height], [700, 500]);
});

test('clampInside: seluruh window dipaksa masuk layar', () => {
    const a = clampInside(win(-50, -50), VW, VH);
    assert.deepEqual([a.x, a.y], [0, 0]);
    const b = clampInside(win(5000, 5000), VW, VH);
    assert.deepEqual([b.x, b.y], [VW - 600, VH - 400]);
});

test('clampInside: window lebih besar dari layar → pojok kiri-atas tetap terlihat', () => {
    const p = clampInside(win(300, 300, 2000, 1000), VW, VH);
    assert.deepEqual([p.x, p.y], [0, 0]);
});
