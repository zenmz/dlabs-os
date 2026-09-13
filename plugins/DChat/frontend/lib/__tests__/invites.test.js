// Unit test lib/invites.js — sentinel undangan grup dchat:invite (interop wire). Round-trip +
// tolak input rusak/invalid. btoa/atob = global Node ≥16.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { encodeInvite, parseInvite } from '../invites.js';

const TOPIC = '1'.repeat(64);
const KEY = '2'.repeat(64);
const M1 = 'a'.repeat(64);
const M2 = 'b'.repeat(64);

test('encode→parse round-trip', () => {
    const enc = encodeInvite({ topic: TOPIC, title: 'Tim Riset', members: [M1, M2], keyHex: KEY });
    assert.ok(enc.startsWith('dchat:invite:'));
    const p = parseInvite(enc);
    assert.equal(p.topic, TOPIC);
    assert.equal(p.title, 'Tim Riset');
    assert.deepEqual(p.members, [M1, M2]);
    assert.equal(p.keyHex, KEY);
});

test('parse: unicode title aman', () => {
    const p = parseInvite(encodeInvite({ topic: TOPIC, title: 'Grup 日本語 😀', members: [M1], keyHex: KEY }));
    assert.equal(p.title, 'Grup 日本語 😀');
});

test('parse: bukan sentinel → null', () => {
    assert.equal(parseInvite('halo biasa'), null);
    assert.equal(parseInvite(null), null);
});

test('parse: topic invalid → null', () => {
    const bad = 'dchat:invite:' + btoa(JSON.stringify({ topic: 'xx', members: [M1] }));
    assert.equal(parseInvite(bad), null);
});

test('parse: keyHex invalid → null (bukan buang undangan)', () => {
    const p = parseInvite(encodeInvite({ topic: TOPIC, title: 'G', members: [M1], keyHex: 'nope' }));
    assert.equal(p.keyHex, null);
    assert.equal(p.topic, TOPIC);
});

test('parse: member non-hex disaring', () => {
    const enc = 'dchat:invite:' + btoa(JSON.stringify({ topic: TOPIC, title: 'G', members: [M1, 'junk'] }));
    assert.deepEqual(parseInvite(enc).members, [M1]);
});
