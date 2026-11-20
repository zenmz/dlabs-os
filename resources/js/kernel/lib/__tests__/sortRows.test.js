// node --test — urutan baris bersama DataGrid & DataGridVirtual.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { sortRows } from '../sortRows.js';

const ids = (rows) => rows.map((r) => r.id);

test('null dir returns rows unchanged', () => {
    const rows = [{ id: 2, v: 2 }, { id: 1, v: 1 }];
    assert.equal(sortRows(rows, { key: 'v', dir: null }), rows);
});

test('numbers compare numerically, not lexically', () => {
    const rows = [{ id: 'a', v: 10 }, { id: 'b', v: 9 }, { id: 'c', v: 100 }];
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc' })), ['b', 'a', 'c']);
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'desc' })), ['c', 'a', 'b']);
});

test('strings use localeCompare base + numeric', () => {
    const rows = [{ id: 1, v: 'item10' }, { id: 2, v: 'Item2' }, { id: 3, v: 'apple' }];
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc' })), [3, 2, 1]);
});

test('null/undefined/empty always sort last in both directions', () => {
    const rows = [{ id: 1, v: null }, { id: 2, v: 5 }, { id: 3, v: '' }, { id: 4, v: 1 }, { id: 5 }];
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc' })), [4, 2, 1, 3, 5]);
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'desc' })), [2, 4, 1, 3, 5]);
});

test('nullsLast=false treats empty as a normal value', () => {
    const rows = [{ id: 1, v: 3 }, { id: 2, v: null }];
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc', nullsLast: false })), [2, 1]);
});

test('stable for equal values, including desc direction', () => {
    const rows = [{ id: 1, v: 1 }, { id: 2, v: 1 }, { id: 3, v: 1 }];
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc' })), [1, 2, 3]);
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'desc' })), [1, 2, 3]);
});

test('tieBreak breaks ties and is not reversed by dir', () => {
    const rows = [{ id: 1, v: 1 }, { id: 2, v: 1 }, { id: 3, v: 0 }];
    const tieBreak = (a, b) => b.id - a.id;
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'asc', tieBreak })), [3, 2, 1]);
    assert.deepEqual(ids(sortRows(rows, { key: 'v', dir: 'desc', tieBreak })), [2, 1, 3]);
});

test('column.sortValue and column.compare are honored', () => {
    const rows = [{ id: 1, n: { x: 3 } }, { id: 2, n: { x: 1 } }];
    const byValue = { key: 'n', sortValue: (r) => r.n.x };
    assert.deepEqual(ids(sortRows(rows, { key: 'n', dir: 'asc', column: byValue })), [2, 1]);
    const byCompare = { key: 'n', compare: (a, b) => b.n.x - a.n.x };
    assert.deepEqual(ids(sortRows(rows, { key: 'n', dir: 'asc', column: byCompare })), [1, 2]);
});

test('does not mutate the input array', () => {
    const rows = [{ id: 1, v: 2 }, { id: 2, v: 1 }];
    sortRows(rows, { key: 'v', dir: 'asc' });
    assert.deepEqual(ids(rows), [1, 2]);
});
