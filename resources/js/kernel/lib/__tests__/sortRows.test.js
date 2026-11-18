// node --test — urutan baris bersama DataGrid & DataGridVirtual.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { sortRows } from '../sortRows.js';

const ids = (rows) => rows.map((r) => r.id);

test('dir null mengembalikan rows apa adanya', () => {
    const rows = [{ id: 2, v: 2 }, { id: 1, v: 1 }];
    assert.equal(sortRows(rows, { key: 'v', dir: null }), rows);
});

test('angka dibandingkan numerik, bukan leksikal', () => {
    const rows = [{ id: 'a', v: 10 }, { id: 'b', v: 9 }, { id: 'c', v: 100 }];
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc' })), ['b', 'a', 'c']);
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'desc' })), ['c', 'a', 'b']);
});

test('string memakai localeCompare base + numeric', () => {
    const rows = [{ id: 1, v: 'item10' }, { id: 2, v: 'Item2' }, { id: 3, v: 'apple' }];
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc' })), [3, 2, 1]);
});

test('null/undefined/kosong selalu di bawah di kedua arah', () => {
    const rows = [{ id: 1, v: null }, { id: 2, v: 5 }, { id: 3, v: '' }, { id: 4, v: 1 }, { id: 5 }];
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc' })), [4, 2, 1, 3, 5]);
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'desc' })), [2, 4, 1, 3, 5]);
});

test('nullsLast=false memperlakukan kosong sebagai nilai biasa', () => {
    const rows = [{ id: 1, v: 3 }, { id: 2, v: null }];
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc', nullsLast: false })), [2, 1]);
});

test('stabil untuk nilai sama, termasuk arah desc', () => {
    const rows = [{ id: 1, v: 1 }, { id: 2, v: 1 }, { id: 3, v: 1 }];
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc' })), [1, 2, 3]);
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'desc' })), [1, 2, 3]);
});

test('tieBreak memutus nilai sama, tidak ikut dibalik oleh dir', () => {
    const rows = [{ id: 1, v: 1 }, { id: 2, v: 1 }, { id: 3, v: 0 }];
    const tieBreak = (a, b) => b.id - a.id;
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc', tieBreak })), [3, 2, 1]);
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'desc', tieBreak })), [2, 1, 3]);
});

test('column.sortValue dan column.compare dipakai', () => {
    const rows = [{ id: 1, n: { x: 3 } }, { id: 2, n: { x: 1 } }];
    const byValue = { key: 'n', sortValue: (r) => r.n.x };
    assert.deepEqual(ids(sortRows(rows, { key: 'n', dir: 'asc', column: byValue })), [2, 1]);
    const byCompare = { key: 'n', compare: (a, b) => b.n.x - a.n.x };
    assert.deepEqual(ids(sortRows(rows, { key: 'n', dir: 'asc', column: byCompare })), [1, 2]);
});

test('tidak memutasi array masukan', () => {
    const rows = [{ id: 1, v: 2 }, { id: 2, v: 1 }];
    sortRows(rows, { key: 'v', dir: 'asc' });
    assert.deepEqual(ids(rows), [1, 2]);
});
