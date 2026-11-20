// Unit test for lib/window.js: the conversation history window.
//
// Guards two SILENT failure modes: a window that takes messages from the wrong end (user sees the oldest
// messages and thinks history is broken), and a nonsensical `shown` falling back to "render everything".
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { windowMessages, WINDOW_STEP } from '../window.js';

const buat = (n) => Array.from({ length: n }, (_, i) => ({ id: i + 1 }));

test('takes the NEWEST messages (tail), not the oldest', () => {
    const w = windowMessages(buat(100), 10);
    assert.equal(w.list.length, 10);
    assert.equal(w.list[0].id, 91, 'jendela harus mulai dari pesan ke-91');
    assert.equal(w.list[9].id, 100, 'pesan terakhir wajib ikut — di situlah user membaca');
});

test('order inside the window stays old→new', () => {
    const ids = windowMessages(buat(50), 5).list.map((m) => m.id);
    assert.deepEqual(ids, [46, 47, 48, 49, 50]);
});

test('hiddenCount + window length = whole history (no message vanishes)', () => {
    const total = 2006; // realistic thread size, not a round number that happens to fit
    const w = windowMessages(buat(total), WINDOW_STEP);
    assert.equal(w.list.length + w.hiddenCount, total);
    assert.equal(w.hasOlder, true);
});

test('history shorter than the window → everything shown, hasOlder false', () => {
    const w = windowMessages(buat(7), 60);
    assert.equal(w.list.length, 7);
    assert.equal(w.hiddenCount, 0);
    assert.equal(w.hasOlder, false, 'tak boleh menawarkan "muat lama" kalau tak ada yang lama');
});

test('exactly window-sized → hasOlder false (boundary, not off-by-one)', () => {
    const w = windowMessages(buat(60), 60);
    assert.equal(w.list.length, 60);
    assert.equal(w.hasOlder, false);
});

test('empty history is safe', () => {
    const w = windowMessages([], 60);
    assert.deepEqual(w.list, []);
    assert.equal(w.hasOlder, false);
    assert.equal(w.hiddenCount, 0);
});

test('nonsensical shown FALLS BACK TO WINDOW_STEP, not to "render everything"', () => {
    // Keeps the original defect from returning through the back door.
    for (const buruk of [0, -5, NaN, undefined, null, Infinity, 'enam puluh']) {
        const w = windowMessages(buat(500), buruk);
        assert.equal(w.list.length, WINDOW_STEP, `shown=${String(buruk)} tak boleh membuka seluruh riwayat`);
        assert.equal(w.hasOlder, true);
    }
});

test('non-array (not loaded yet) does not throw', () => {
    const w = windowMessages(undefined, 60);
    assert.deepEqual(w.list, []);
    assert.equal(w.hasOlder, false);
});

test('fractional shown is floored, never exceeds the request', () => {
    assert.equal(windowMessages(buat(100), 10.9).list.length, 10);
});
