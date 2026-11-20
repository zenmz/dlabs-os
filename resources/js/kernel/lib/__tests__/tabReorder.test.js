import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { insertIndex, moveItem, passedThreshold } from '../tabReorder.js';

describe('tabReorder', () => {
    it('insertIndex picks the position by midpoint', () => {
        const mids = [50, 150, 250];
        assert.equal(insertIndex(mids, 10), 0);
        assert.equal(insertIndex(mids, 50), 1);
        assert.equal(insertIndex(mids, 200), 2);
        assert.equal(insertIndex(mids, 999), 3);
        assert.equal(insertIndex([], 5), 0);
    });

    it('moveItem moves without mutating the input', () => {
        const src = ['a', 'b', 'c', 'd'];
        assert.deepEqual(moveItem(src, 0, 2), ['b', 'c', 'a', 'd']);
        assert.deepEqual(moveItem(src, 3, 0), ['d', 'a', 'b', 'c']);
        assert.deepEqual(src, ['a', 'b', 'c', 'd']);
    });

    it('moveItem is safe for invalid or identical indexes', () => {
        assert.deepEqual(moveItem(['a', 'b'], 1, 1), ['a', 'b']);
        assert.deepEqual(moveItem(['a', 'b'], 5, 0), ['a', 'b']);
        assert.deepEqual(moveItem(['a', 'b'], 0, 99), ['b', 'a']);
    });

    it('passedThreshold uses a 6px threshold', () => {
        assert.equal(passedThreshold(100, 105), false);
        assert.equal(passedThreshold(100, 94), true);
        assert.equal(passedThreshold(100, 106), true);
    });
});
