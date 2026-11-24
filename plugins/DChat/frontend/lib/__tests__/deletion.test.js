// node --test — delete-for-everyone keys and who may delete.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { delKey, deletedBy, deletionAllowed, parseDelKey } from '../deletion.js';

test('del key round-trips', () => {
    assert.equal(delKey('abc', 12), 'del:abc:12');
    assert.deepEqual(parseDelKey('del:abc:12'), { author: 'abc', ts: 12 });
});

test('non-del keys and broken keys are ignored', () => {
    assert.equal(parseDelKey('msg:abc:12'), null);
    assert.equal(parseDelKey('del:abc'), null);
    assert.equal(parseDelKey('del:abc:x'), null);
    assert.equal(parseDelKey(null), null);
});

test('deletedBy reads the claim only from an object', () => {
    assert.equal(deletedBy({ by: 'me' }), 'me');
    assert.equal(deletedBy('me'), null);
    assert.equal(deletedBy(null), null);
});

test('the author may always delete', () => {
    assert.equal(deletionAllowed('a', 'a', []), true);
    assert.equal(deletionAllowed('a', 'a', null), true);
});

test('only an admin of the group may delete someone else', () => {
    assert.equal(deletionAllowed('admin', 'b', ['admin']), true);
    assert.equal(deletionAllowed('c', 'b', ['admin']), false);
    assert.equal(deletionAllowed('c', 'b', []), false);
    assert.equal(deletionAllowed('c', 'b', null), false);
});

test('missing ids are refused', () => {
    assert.equal(deletionAllowed('', 'b', ['']), false);
    assert.equal(deletionAllowed('a', '', ['a']), false);
});
