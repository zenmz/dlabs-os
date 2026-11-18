import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { insertIndex, moveItem, passedThreshold } from '../tabReorder.js';

describe('tabReorder', () => {
    it('insertIndex memilih posisi berdasarkan titik tengah', () => {
        const mids = [50, 150, 250];
        assert.equal(insertIndex(mids, 10), 0);
        assert.equal(insertIndex(mids, 50), 1);
        assert.equal(insertIndex(mids, 200), 2);
        assert.equal(insertIndex(mids, 999), 3);
        assert.equal(insertIndex([], 5), 0);
    });

    it('moveItem memindahkan tanpa mengubah input', () => {
        const src = ['a', 'b', 'c', 'd'];
        assert.deepEqual(moveItem(src, 0, 2), ['b', 'c', 'a', 'd']);
        assert.deepEqual(moveItem(src, 3, 0), ['d', 'a', 'b', 'c']);
        assert.deepEqual(src, ['a', 'b', 'c', 'd']);
    });

    it('moveItem aman untuk indeks tak valid atau sama', () => {
        assert.deepEqual(moveItem(['a', 'b'], 1, 1), ['a', 'b']);
        assert.deepEqual(moveItem(['a', 'b'], 5, 0), ['a', 'b']);
        assert.deepEqual(moveItem(['a', 'b'], 0, 99), ['b', 'a']);
    });

    it('passedThreshold memakai ambang 6px', () => {
        assert.equal(passedThreshold(100, 105), false);
        assert.equal(passedThreshold(100, 94), true);
        assert.equal(passedThreshold(100, 106), true);
    });
});
