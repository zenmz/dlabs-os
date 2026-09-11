// node --test — penempatan rail dock.
//
// Dua cacat yang memicu berkas ini, keduanya senyap:
// 1. Rail menyerah ke scroll padahal layar masih punya ruang horizontal untuk
//    kolom kedua — tak ada error, ikonnya cuma mengecil dan tenggelam.
// 2. Drag-reorder yang cuma membandingkan Y: di dua kolom, dua ikon bertetangga
//    horizontal punya Y identik, jadi item mendarat di slot yang salah tanpa
//    tanda apa pun.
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

test('lapang → ukuran maksimum, satu kolom, tanpa scroll', () => {
    const l = layout(5, 900);
    assert.deepEqual(l, { icon: DOCK_ICON_MAX, gap: DOCK_GAP_MAX, cols: 1, scroll: false });
});

test('sedikit sesak → MENGECIL dulu, bukan langsung pecah dua kolom', () => {
    // 15 app (jumlah di screenshot pemicu) pada viewport ~800px: masih muat satu
    // kolom asal ikonnya menyusut. Kolom kedua belum boleh muncul di sini.
    const l = layout(15, 760);
    assert.equal(l.cols, 1);
    assert.equal(l.scroll, false);
    assert.ok(l.icon < DOCK_ICON_MAX, `ikon harus menyusut, dapat ${l.icon}`);
    assert.ok(l.icon >= DOCK_ICON_MIN);
});

test('satu kolom mustahil walau minimum → pecah jadi dua kolom, masih tanpa scroll', () => {
    // 22 app @ 32px + gap 6px sudah > 800px di satu kolom; di dua kolom muat lagi.
    const l = layout(22, 800);
    assert.equal(l.cols, 2);
    assert.equal(l.scroll, false);
});

test('dua kolom pun tak cukup → kunci ke minimum + scroll', () => {
    const l = layout(120, 600);
    assert.deepEqual(l, { icon: DOCK_ICON_MIN, gap: DOCK_GAP_MIN, cols: 2, scroll: true });
});

test('kolom kedua memakai ukuran penuh lagi kalau muat', () => {
    // Ambang naik-turun: begitu pecah dua kolom, tinggi yang dibutuhkan separuh,
    // jadi ikon boleh kembali membesar alih-alih tetap tertinggal di ukuran kecil.
    const l = layout(30, 900);
    assert.equal(l.cols, 2);
    assert.ok(l.icon > DOCK_ICON_MIN, `ikon tak boleh mentok minimum, dapat ${l.icon}`);
});

test('dock kosong → ukuran default, tak ada pembagian nol', () => {
    const l = layout(0, 800);
    assert.deepEqual(l, { icon: DOCK_ICON_MAX, gap: DOCK_GAP_MAX, cols: 1, scroll: false });
});

test('tanpa DSystem butuh ruang lebih sedikit daripada dengan DSystem', () => {
    const withSystem = layout(20, 700, true);
    const without = layout(20, 700, false);
    assert.ok(
        without.icon >= withSystem.icon,
        'baris DSystem harus ikut terhitung, bukan diabaikan'
    );
});

// --- insertionIndex ---------------------------------------------------------

// Satu kolom: 4 item 48px, gap 12px, mulai y=100.
const oneCol = Array.from({ length: 4 }, (_, i) => ({
    left: 20,
    top: 100 + i * 60,
    width: 48,
    height: 48,
}));

test('satu kolom: pointer di atas semua item → sisip di awal', () => {
    assert.equal(insertionIndex(oneCol, { x: 44, y: 90 }), 0);
});

test('satu kolom: pointer di bawah semua item → sisip di akhir', () => {
    assert.equal(insertionIndex(oneCol, { x: 44, y: 400 }), oneCol.length);
});

test('satu kolom: pointer di antara item ke-2 dan ke-3 → sisip di index 2', () => {
    assert.equal(insertionIndex(oneCol, { x: 44, y: 215 }), 2);
});

// Dua kolom, urutan baca: (0,0) (1,0) / (0,1) (1,1) / (0,2) (1,2).
const twoCol = [0, 1, 2].flatMap((row) =>
    [0, 1].map((col) => ({
        left: 20 + col * 60,
        top: 100 + row * 60,
        width: 48,
        height: 48,
    }))
);

test('dua kolom: pointer di kiri item pertama baris ke-2 → sisip sebelum item itu', () => {
    // Baris ke-2 = index 2 & 3. Pointer sebaris, di kiri keduanya.
    assert.equal(insertionIndex(twoCol, { x: 25, y: 184 }), 2);
});

test('dua kolom: pointer di KANAN kolom pertama baris ke-2 → sisip di index 3, bukan 2', () => {
    // Inilah kasus yang comparator Y-only tak bisa bedakan: y sama persis,
    // hanya x yang memisahkan slot 2 dari slot 3.
    assert.equal(insertionIndex(twoCol, { x: 75, y: 184 }), 3);
});

test('dua kolom: pointer di kanan kolom kedua baris terakhir → sisip di akhir', () => {
    assert.equal(insertionIndex(twoCol, { x: 130, y: 304 }), twoCol.length);
});

test('daftar kosong (satu-satunya item sedang diseret) → index 0', () => {
    assert.equal(insertionIndex([], { x: 44, y: 200 }), 0);
});
