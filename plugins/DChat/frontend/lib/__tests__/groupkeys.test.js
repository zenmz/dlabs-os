// Unit test for lib/groupkeys.js: the group key rotation sentinel `dchat:groupkey:`.
// The payload carries the ENCRYPTION KEY, so a wrong acceptance makes the group unreadable (or worse,
// readable by someone just removed).

import test from 'node:test';
import assert from 'node:assert/strict';
import { encodeGroupKey, parseGroupKey } from '../groupkeys.js';

const TOPIC = 'a'.repeat(64);
const KEY = 'b'.repeat(64);
const M1 = 'c'.repeat(64);

// Node lacks global btoa/atob in some versions used here; provide them like a browser so the lib is tested as-is.
globalThis.btoa ||= (s) => Buffer.from(s, 'binary').toString('base64');
globalThis.atob ||= (s) => Buffer.from(s, 'base64').toString('binary');

test('round-trip carries topic, epoch, key, and remaining members', () => {
    const enc = encodeGroupKey({ topic: TOPIC, epoch: 3, keyHex: KEY, members: [M1] });
    assert.ok(enc.startsWith('dchat:groupkey:'));
    assert.deepEqual(parseGroupKey(enc), { topic: TOPIC, epoch: 3, keyHex: KEY, members: [M1] });
});

test('plain text and other sentinels are not rotations', () => {
    assert.equal(parseGroupKey('halo biasa'), null);
    assert.equal(parseGroupKey(null), null);
    // An invite must NOT be read as a rotation; the sentinels are deliberately distinct.
    assert.equal(parseGroupKey('dchat:invite:' + globalThis.btoa('{}')), null);
});

test('corrupt payload is rejected, not guessed', () => {
    const bad = (o) => 'dchat:groupkey:' + globalThis.btoa(JSON.stringify(o));
    assert.equal(parseGroupKey(bad({ topic: 'xx', epoch: 1, keyHex: KEY })), null, 'topic bukan hex32');
    assert.equal(parseGroupKey(bad({ topic: TOPIC, epoch: 1, keyHex: 'nope' })), null, 'kunci bukan hex32');
    assert.equal(parseGroupKey(bad({ topic: TOPIC, keyHex: KEY })), null, 'tanpa epoch');
    assert.equal(parseGroupKey(bad({ topic: TOPIC, epoch: 1.5, keyHex: KEY })), null, 'epoch pecahan');
    assert.equal(parseGroupKey('dchat:groupkey:bukan-base64!!'), null);
});

test('epoch 0 is rejected: it is the initial group epoch, not a rotation', () => {
    const enc = 'dchat:groupkey:' + globalThis.btoa(JSON.stringify({ topic: TOPIC, epoch: 0, keyHex: KEY }));
    assert.equal(parseGroupKey(enc), null);
});

test('non-hex32 members are filtered, not fatal to the whole payload', () => {
    const enc = 'dchat:groupkey:' + globalThis.btoa(JSON.stringify({
        topic: TOPIC, epoch: 2, keyHex: KEY, members: [M1, 'sampah'],
    }));
    assert.deepEqual(parseGroupKey(enc).members, [M1]);
});
