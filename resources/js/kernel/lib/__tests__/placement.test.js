// node --test — penempatan lapisan di titik kursor.
//
// Cacat yang memicu berkas ini: context menu desktop meluber 130px ke kanan &
// 107px ke bawah saat diklik dekat pojok. Tak ada error, tak ada warning —
// menunya cuma ada di luar layar. Angka-angka di bawah memakai ukuran menu
// sungguhan (160×137) supaya regresinya nyata, bukan abstrak.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { DEFAULT_MARGIN, clampToBounds, placeAtPoint } from '../placement.js';

const VP = { w: 1600, h: 802 };
const MENU = { width: 160, height: 137 };

const place = (x, y, box = MENU, viewport = VP) => placeAtPoint({ x, y, ...box, viewport });

test('titik di tengah layar → posisi tidak diubah sama sekali', () => {
    const p = place(400, 300);
    assert.deepEqual([p.x, p.y], [400, 300]);
    assert.equal(p.maxHeight, null);
});

test('mepet kanan → flip ke kiri titik klik, bukan sekadar digeser', () => {
    // Kasus tepi layar: klik 30px dari pojok kanan-bawah.
    const p = place(1570, 772);
    assert.equal(p.x, 1570 - MENU.width, 'dibuka ke kiri titik');
    assert.equal(p.y, 772 - MENU.height, 'dibuka ke atas titik');
});

test('hasil flip tak pernah keluar viewport', () => {
    const p = place(1570, 772);
    assert.ok(p.x >= DEFAULT_MARGIN, `x=${p.x}`);
    assert.ok(p.y >= DEFAULT_MARGIN, `y=${p.y}`);
    assert.ok(p.x + MENU.width <= VP.w, `right=${p.x + MENU.width}`);
    assert.ok(p.y + MENU.height <= VP.h, `bottom=${p.y + MENU.height}`);
});

test('tepat di batas muat → tetap arah normal (jangan flip tanpa alasan)', () => {
    const x = VP.w - MENU.width - DEFAULT_MARGIN;
    assert.equal(place(x, 100).x, x);
});

test('lewat satu piksel dari batas → baru flip', () => {
    const x = VP.w - MENU.width - DEFAULT_MARGIN + 1;
    assert.equal(place(x, 100).x, x - MENU.width);
});

test('flip pun tak muat (titik dekat kiri TAPI kotak terlalu lebar) → clamp ke dalam', () => {
    const box = { width: 900, height: 100 };
    const p = place(760, 100, box, { w: 1000, h: 800 });
    // Normal (760) meluber; flip (760-900 = -140) di luar layar → clamp ke
    // 1000-900-8 = 92.
    assert.equal(p.x, 1000 - 900 - DEFAULT_MARGIN);
    assert.ok(p.x >= DEFAULT_MARGIN);
});

test('kotak lebih besar dari viewport → mepet tepi awal, bukan koordinat negatif', () => {
    const box = { width: 300, height: 1200 };
    const p = place(50, 50, box, { w: 200, h: 400 });
    assert.equal(p.x, DEFAULT_MARGIN);
    assert.equal(p.y, DEFAULT_MARGIN);
});

test('kotak lebih tinggi dari ruang mana pun → maxHeight diisi supaya konsumen bisa scroll', () => {
    const box = { width: 160, height: 700 };
    const p = place(400, 400, box, { w: 1000, h: 600 });
    assert.equal(p.maxHeight, 600 - DEFAULT_MARGIN * 2);
});

test('maxHeight null selama kotaknya masih muat di salah satu sisi titik', () => {
    // Ruang di ATAS titik (700-8=692) cukup untuk kotak 600 walau ruang di bawah
    // cuma 92 — jadi tak perlu di-scroll, cukup di-flip.
    const box = { width: 160, height: 600 };
    const p = place(700, 700, box, { w: 1000, h: 800 });
    assert.equal(p.maxHeight, null);
    assert.equal(p.y, 100);
});

test('kotak belum terukur (0×0) → titik dipakai apa adanya, tanpa maxHeight', () => {
    const p = place(1570, 772, { width: 0, height: 0 });
    assert.deepEqual([p.x, p.y, p.maxHeight], [1570, 772, null]);
});

test('viewport hilang/nol tidak melempar & tidak menghasilkan NaN', () => {
    const p = placeAtPoint({ x: 10, y: 10, ...MENU, viewport: undefined });
    assert.ok(Number.isFinite(p.x) && Number.isFinite(p.y));
});

test('titik negatif (di luar layar) tetap ditarik ke dalam margin', () => {
    const p = place(-50, -50);
    assert.deepEqual([p.x, p.y], [DEFAULT_MARGIN, DEFAULT_MARGIN]);
});

// clampToBounds — kotak yang DISERET (FloatingPanel, PiP). Beda aturan dari
// placeAtPoint: tak boleh flip (kotak yang melompat ke sisi seberang di tengah
// gerakan terasa seperti bug), cuma tak boleh hilang dari layar.
const clampArgs = (x, y, box = { width: 240, height: 160 }, bounds = { w: 1600, h: 802 }) => ({
    x,
    y,
    ...box,
    bounds,
});

test('clampToBounds: di dalam batas → tidak diubah', () => {
    const p = clampToBounds(clampArgs(300, 200));
    assert.deepEqual([p.x, p.y], [300, 200]);
});

test('clampToBounds: diseret lewat tepi kanan-bawah → ditahan, TIDAK di-flip', () => {
    const p = clampToBounds(clampArgs(5000, 5000));
    assert.deepEqual([p.x, p.y], [1600 - 240 - DEFAULT_MARGIN, 802 - 160 - DEFAULT_MARGIN]);
});

test('clampToBounds: diseret lewat tepi kiri-atas → ditahan di margin', () => {
    const p = clampToBounds(clampArgs(-800, -800));
    assert.deepEqual([p.x, p.y], [DEFAULT_MARGIN, DEFAULT_MARGIN]);
});

test('clampToBounds: batas lebih kecil dari kotak → tepi AWAL yang dipertahankan', () => {
    // Tepi awal memuat judul & tombol tutup; menahan tepi akhir akan menyembunyikan
    // justru bagian yang dibutuhkan untuk memindahkan/menutupnya.
    const p = clampToBounds(clampArgs(400, 400, { width: 240, height: 160 }, { w: 100, h: 100 }));
    assert.deepEqual([p.x, p.y], [DEFAULT_MARGIN, DEFAULT_MARGIN]);
});

test('clampToBounds: batas bukan viewport (kontainer FloatingPanel)', () => {
    const p = clampToBounds(clampArgs(900, 900, { width: 320, height: 220 }, { w: 600, h: 400 }));
    assert.deepEqual([p.x, p.y], [600 - 320 - DEFAULT_MARGIN, 400 - 220 - DEFAULT_MARGIN]);
});

test('clampToBounds: bounds hilang tidak melempar & tidak menghasilkan NaN', () => {
    const p = clampToBounds({ x: 10, y: 10, width: 100, height: 100, bounds: undefined });
    assert.ok(Number.isFinite(p.x) && Number.isFinite(p.y));
});
