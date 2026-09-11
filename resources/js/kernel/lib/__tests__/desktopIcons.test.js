// node --test — grid ikon desktop.
//
// Semua cacat di modul ini senyap: ikon yang mendarat satu sel meleset, dua ikon
// yang bertumpuk, atau rubber-band yang melewatkan ubin di tepi tak menimbulkan
// error apa pun. Angka viewport di bawah memakai ukuran layar nyata supaya
// regresinya konkret.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import {
    CELL_H,
    CELL_W,
    EDGE_MARGIN,
    arrangeAll,
    cellToRect,
    cellsInRect,
    clampCell,
    findFreeCell,
    firstFreeCell,
    gridMetrics,
    moveSelection,
    pointToCell,
} from '../desktopIcons.js';

const VIEWPORT = { width: 1600, height: 900, top: 40, left: 120 };
const M = gridMetrics(VIEWPORT);

test('metrics: kolom & baris dihitung dari ruang yang benar-benar terpakai', () => {
    // (1600 - 120 - 32) / 88 = 16,4 → 16 ; (900 - 40 - 32) / 96 = 8,6 → 8
    assert.deepEqual([M.cols, M.rows], [16, 8]);
});

test('metrics: ruang yang disisakan untuk rail memangkas jumlah kolom', () => {
    const noRail = gridMetrics({ ...VIEWPORT, left: 0 });
    assert.ok(noRail.cols > M.cols, 'rail yang lebih lebar harus menyisakan kolom lebih sedikit');
});

test('metrics: viewport mungil tetap menyisakan satu sel, bukan nol', () => {
    const tiny = gridMetrics({ width: 100, height: 80, top: 40, left: 120 });
    assert.deepEqual([tiny.cols, tiny.rows], [1, 1]);
});

test('kolom 0 duduk sesudah ruang rail, bukan mepet tepi layar', () => {
    const rect = cellToRect({ col: 0, row: 0 }, M);
    assert.equal(rect.left, 120 + EDGE_MARGIN);
    assert.equal(rect.top, 40 + EDGE_MARGIN);
});

test('kolom bertambah ke kanan', () => {
    const a = cellToRect({ col: 0, row: 0 }, M);
    const b = cellToRect({ col: 1, row: 0 }, M);
    assert.equal(b.left, a.left + CELL_W);
});

test('pointToCell membalik cellToRect untuk titik di dalam sel', () => {
    for (const cell of [{ col: 0, row: 0 }, { col: 3, row: 5 }, { col: 15, row: 7 }]) {
        const rect = cellToRect(cell, M);
        const back = pointToCell({ x: rect.left + CELL_W / 2, y: rect.top + CELL_H / 2 }, M);
        assert.deepEqual(back, cell);
    }
});

test('titik di luar grid dijepit, tidak menghasilkan sel negatif', () => {
    assert.deepEqual(pointToCell({ x: -500, y: -500 }, M), { col: 0, row: 0 });
    assert.deepEqual(pointToCell({ x: 5000, y: 5000 }, M), { col: M.cols - 1, row: M.rows - 1 });
});

test('clampCell menjaga sel tetap di dalam grid', () => {
    assert.deepEqual(clampCell({ col: 99, row: -3 }, M), { col: M.cols - 1, row: 0 });
});

// --- findFreeCell -----------------------------------------------------------

test('sel target kosong → dipakai apa adanya', () => {
    assert.deepEqual(findFreeCell({ col: 2, row: 2 }, [{ col: 5, row: 5 }], M), { col: 2, row: 2 });
});

test('sel target terisi → geser LURUS ke tetangga, bukan diagonal', () => {
    const spot = findFreeCell({ col: 2, row: 2 }, [{ col: 2, row: 2 }], M);
    const straight = [
        { col: 1, row: 2 },
        { col: 3, row: 2 },
        { col: 2, row: 1 },
        { col: 2, row: 3 },
    ];
    assert.ok(
        straight.some((c) => c.col === spot.col && c.row === spot.row),
        `harus geser lurus, dapat ${JSON.stringify(spot)}`
    );
});

test('cincin pertama penuh → lompat ke cincin kedua, tetap yang terdekat', () => {
    const ring1 = [];
    for (let dc = -1; dc <= 1; dc++) {
        for (let dr = -1; dr <= 1; dr++) ring1.push({ col: 4 + dc, row: 4 + dr });
    }
    const spot = findFreeCell({ col: 4, row: 4 }, ring1, M);
    assert.equal(Math.max(Math.abs(spot.col - 4), Math.abs(spot.row - 4)), 2);
});

test('grid penuh → kembalikan target ter-clamp, jangan menggantung selamanya', () => {
    const small = gridMetrics({ width: 2 * CELL_W + 32, height: 1 * CELL_H + 32, top: 0, left: 0 });
    const all = [];
    for (let c = 0; c < small.cols; c++) {
        for (let r = 0; r < small.rows; r++) all.push({ col: c, row: r });
    }
    assert.deepEqual(findFreeCell({ col: 0, row: 0 }, all, small), { col: 0, row: 0 });
});

test('sel di luar batas tak pernah dipilih sebagai sel bebas', () => {
    const spot = findFreeCell({ col: 0, row: 0 }, [{ col: 0, row: 0 }], M);
    assert.ok(spot.col >= 0 && spot.row >= 0 && spot.col < M.cols && spot.row < M.rows);
});

// --- rubber band ------------------------------------------------------------

const ITEMS = [
    { slug: 'a', col: 0, row: 0 },
    { slug: 'b', col: 1, row: 0 },
    { slug: 'c', col: 0, row: 1 },
];

test('kotak seleksi menangkap ubin yang benar-benar disapu', () => {
    const a = cellToRect({ col: 0, row: 0 }, M);
    const rect = { x1: a.left + 4, y1: a.top + 4, x2: a.left + CELL_W - 4, y2: a.top + CELL_H - 4 };
    assert.deepEqual(cellsInRect(ITEMS, rect, M), ['a']);
});

test('menyentuh sebagian ubin sudah cukup untuk memilihnya', () => {
    const a = cellToRect({ col: 0, row: 0 }, M);
    const b = cellToRect({ col: 1, row: 0 }, M);
    const rect = { x1: a.left + CELL_W - 4, y1: a.top + 10, x2: b.left + 4, y2: a.top + 20 };
    assert.deepEqual(cellsInRect(ITEMS, rect, M).sort(), ['a', 'b']);
});

test('kotak seleksi yang diseret mundur (x2 < x1) tetap benar', () => {
    const a = cellToRect({ col: 0, row: 0 }, M);
    const forward = { x1: a.left + 2, y1: a.top + 2, x2: a.left + 30, y2: a.top + 30 };
    const backward = { x1: a.left + 30, y1: a.top + 30, x2: a.left + 2, y2: a.top + 2 };
    assert.deepEqual(cellsInRect(ITEMS, forward, M), cellsInRect(ITEMS, backward, M));
});

test('kotak seleksi di area kosong tidak memilih apa pun', () => {
    const far = cellToRect({ col: 10, row: 6 }, M);
    const rect = { x1: far.left, y1: far.top, x2: far.left + 20, y2: far.top + 20 };
    assert.deepEqual(cellsInRect(ITEMS, rect, M), []);
});

// --- arrange & move ---------------------------------------------------------

test('Rapikan mengisi ke bawah dulu, baru pindah kolom', () => {
    const many = Array.from({ length: M.rows + 2 }, (_, i) => ({ slug: `s${i}`, col: 9, row: 9 }));
    const tidy = arrangeAll(many, M);
    assert.deepEqual(tidy[0], { slug: 's0', col: 0, row: 0 });
    assert.deepEqual(tidy[M.rows - 1], { slug: `s${M.rows - 1}`, col: 0, row: M.rows - 1 });
    assert.deepEqual(tidy[M.rows], { slug: `s${M.rows}`, col: 1, row: 0 });
});

test('Rapikan tak pernah menaruh dua ikon di sel sama', () => {
    const many = Array.from({ length: 30 }, (_, i) => ({ slug: `s${i}`, col: 0, row: 0 }));
    const keys = arrangeAll(many, M).map((i) => `${i.col}:${i.row}`);
    assert.equal(new Set(keys).size, keys.length);
});

test('memindah seleksi menggeser seluruh anggotanya dengan offset sama', () => {
    const moved = moveSelection(ITEMS, ['a', 'b'], { col: 0, row: 3 }, M);
    assert.deepEqual(
        moved.filter((i) => i.slug !== 'c').map((i) => [i.slug, i.col, i.row]),
        [['a', 0, 3], ['b', 1, 3]]
    );
});

test('ikon yang tidak ikut pindah jadi rintangan, bukan ditimpa', () => {
    const moved = moveSelection(ITEMS, ['a'], { col: 0, row: 1 }, M);
    const a = moved.find((i) => i.slug === 'a');
    const c = moved.find((i) => i.slug === 'c');
    assert.deepEqual([c.col, c.row], [0, 1], 'ikon diam tak boleh bergeser');
    assert.ok(!(a.col === c.col && a.row === c.row), 'ikon yang dipindah tak boleh menimpa');
});

test('dua anggota seleksi tak pernah mendarat di sel yang sama', () => {
    // Keduanya menuju sel yang sama: offset dipakai apa adanya akan menumpuk.
    const stacked = [
        { slug: 'a', col: 0, row: 0 },
        { slug: 'b', col: 0, row: 1 },
    ];
    const moved = moveSelection(stacked, ['a', 'b'], { col: 3, row: 0 }, M);
    const keys = moved.map((i) => `${i.col}:${i.row}`);
    assert.equal(new Set(keys).size, 2);
});

test('firstFreeCell melewati sel yang sudah terisi', () => {
    const taken = [
        { col: 0, row: 0 },
        { col: 0, row: 1 },
    ];
    assert.deepEqual(firstFreeCell(taken, M), { col: 0, row: 2 });
});

test('firstFreeCell pindah ke kolom berikutnya saat kolom pertama penuh', () => {
    const taken = Array.from({ length: M.rows }, (_, r) => ({ col: 0, row: r }));
    assert.deepEqual(firstFreeCell(taken, M), { col: 1, row: 0 });
});
