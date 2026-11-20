import { test } from 'node:test';
import assert from 'node:assert/strict';
import { draftKey, readDrafts, withDraft } from '../drafts.js';

const memoryStorage = (initial = {}) => {
    const data = { ...initial };
    return { getItem: (k) => (k in data ? data[k] : null), setItem: (k, v) => { data[k] = String(v); } };
};

test('drafts are stored per identity', () => {
    assert.notEqual(draftKey('a'), draftKey('b'));
});

test('withDraft keeps each conversation separate', () => {
    let all = withDraft({}, 'c1', 'halo', []);
    all = withDraft(all, 'g2', 'rapat jam 3', [{ id: 'x', name: 'X' }]);
    assert.deepEqual(all.c1, { text: 'halo', mentions: [] });
    assert.equal(all.g2.mentions[0].id, 'x');
});

test('a blank draft removes the entry instead of storing whitespace', () => {
    const all = withDraft({ c1: { text: 'halo', mentions: [] } }, 'c1', '   ');
    assert.equal('c1' in all, false);
});

test('withDraft does not mutate the previous map', () => {
    const before = { c1: { text: 'a', mentions: [] } };
    withDraft(before, 'c1', '');
    assert.equal(before.c1.text, 'a');
});

test('readDrafts survives missing, corrupt, or non-object storage', () => {
    assert.deepEqual(readDrafts(memoryStorage(), 'k'), {});
    assert.deepEqual(readDrafts(memoryStorage({ k: '{rusak' }), 'k'), {});
    assert.deepEqual(readDrafts(memoryStorage({ k: '[1,2]' }), 'k'), {});
    assert.deepEqual(readDrafts(undefined, 'k'), {});
});
