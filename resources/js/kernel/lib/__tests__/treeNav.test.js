// node --test — perataan pohon & pencarian ancestor untuk TreeView.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { ancestorsOf, flattenVisible } from '../treeNav.js';

const tree = [
    { id: 'a', children: [{ id: 'a1', children: [{ id: 'a1x' }] }, { id: 'a2' }] },
    { id: 'b', children: [] },
    { id: 'c' },
];
const getId = (n) => n.id;
const ids = (rows) => rows.map((r) => r.id);

test('semua tertutup → hanya baris akar', () => {
    const rows = flattenVisible(tree, { getId, isOpen: () => false });
    assert.deepEqual(ids(rows), ['a', 'b', 'c']);
    assert.deepEqual(rows.map((r) => r.hasKids), [true, false, false]);
});

test('open ikut turun dengan level & parentId yang benar', () => {
    const open = { a: true, a1: true };
    const rows = flattenVisible(tree, { getId, isOpen: (n) => !!open[n.id] });
    assert.deepEqual(ids(rows), ['a', 'a1', 'a1x', 'a2', 'b', 'c']);
    assert.deepEqual(rows.map((r) => r.level), [0, 1, 2, 1, 0, 0]);
    assert.deepEqual(rows.map((r) => r.parentId), [undefined, 'a', 'a1', 'a', undefined, undefined]);
});

test('anak induk tertutup tidak muncul walau cucunya open', () => {
    const rows = flattenVisible(tree, { getId, isOpen: (n) => n.id === 'a1' });
    assert.deepEqual(ids(rows), ['a', 'b', 'c']);
});

test('node lazy: hasKids dari opsi, anak belum termuat tidak dirender', () => {
    const lazy = [{ id: 'd', type: 'dir' }];
    const rows = flattenVisible(lazy, {
        getId,
        getKids: () => undefined,
        isOpen: () => true,
        hasKids: (n) => n.type === 'dir',
    });
    assert.deepEqual(rows.map((r) => [r.id, r.hasKids]), [['d', true]]);
});

test('getKids kustom (cache) dipakai menggantikan node.children', () => {
    const cache = { d: [{ id: 'd1' }] };
    const rows = flattenVisible([{ id: 'd' }], {
        getId,
        getKids: (n) => cache[n.id],
        isOpen: () => true,
        hasKids: () => true,
    });
    assert.deepEqual(ids(rows), ['d', 'd1']);
});

test('ancestorsOf: urutan akar → induk', () => {
    assert.deepEqual(ancestorsOf(tree, 'a1x', { getId }), ['a', 'a1']);
    assert.deepEqual(ancestorsOf(tree, 'a2', { getId }), ['a']);
});

test('ancestorsOf: akar → [], tak ditemukan → null', () => {
    assert.deepEqual(ancestorsOf(tree, 'c', { getId }), []);
    assert.equal(ancestorsOf(tree, 'zzz', { getId }), null);
});

test('ancestorsOf: hanya menelusuri anak yang diketahui lewat getKids', () => {
    const cache = {};
    assert.equal(ancestorsOf([{ id: 'd' }], 'd1', { getId, getKids: (n) => cache[n.id] }), null);
    cache.d = [{ id: 'd1' }];
    assert.deepEqual(ancestorsOf([{ id: 'd' }], 'd1', { getId, getKids: (n) => cache[n.id] }), ['d']);
});
