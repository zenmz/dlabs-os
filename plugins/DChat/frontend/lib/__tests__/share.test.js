// lib/share.js: share requests are validated with the card rules and a sent nonce is never sent twice.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createShareLedger, parseShare } from '../share.js';

const NONCE = '0123456789abcdef'.repeat(2);

function memoryStorage() {
    const data = new Map();
    return {
        getItem: (k) => (data.has(k) ? data.get(k) : null),
        setItem: (k, v) => data.set(k, String(v)),
        data,
    };
}

test('valid request is accepted and the nonce normalised', () => {
    assert.deepEqual(
        parseShare({ kind: 'dspec.doc', ref: 'abc:def', nonce: NONCE.toUpperCase() }),
        { kind: 'dspec.doc', ref: 'abc:def', nonce: NONCE },
    );
});

test('malformed requests are rejected', () => {
    for (const share of [
        null, 'x', [],
        { kind: 'DSpec.doc', ref: 'r', nonce: NONCE },
        { kind: 'dspec.doc', ref: 'a b', nonce: NONCE },
        { kind: 'dspec.doc', ref: 'r' },
        { kind: 'dspec.doc', ref: 'r', nonce: 'xyz' },
        { kind: 'dspec.doc', ref: 'r', nonce: 'ab12' },
        { kind: 'dspec.doc', ref: 'r', nonce: 'f'.repeat(65) },
    ]) {
        assert.equal(parseShare(share), null, JSON.stringify(share));
    }
});

test('a recorded nonce survives a new ledger on the same storage', () => {
    const storage = memoryStorage();
    createShareLedger(storage).record(NONCE);
    const ledger = createShareLedger(storage);
    assert.ok(ledger.has(NONCE));
    assert.equal(ledger.has('f'.repeat(32)), false);
});

test('ledger is bounded and tolerates corrupt storage', () => {
    const storage = memoryStorage();
    const ledger = createShareLedger(storage);
    for (let i = 0; i < 250; i++) ledger.record(i.toString(16).padStart(32, '0'));
    assert.equal(JSON.parse(storage.data.get('dchatv2.shared')).length, 200);
    assert.equal(ledger.has('0'.repeat(32)), false);
    assert.ok(ledger.has((249).toString(16).padStart(32, '0')));

    storage.setItem('dchatv2.shared', '{not json');
    assert.equal(ledger.has(NONCE), false);
    ledger.record(NONCE);
    assert.ok(ledger.has(NONCE));
});

test('no storage at all degrades to not-seen', () => {
    const ledger = createShareLedger(null);
    ledger.record(NONCE);
    assert.equal(ledger.has(NONCE), false);
});
