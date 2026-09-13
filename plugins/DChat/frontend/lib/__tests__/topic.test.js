// Unit test lib/topic.js — derivasi topic 1:1 WAJIB deterministik + simetris (interop wire).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { topicFor } from '../topic.js';
import { sha256Fallback } from '../crypto.js';

const A = 'a'.repeat(64);
const B = 'f'.repeat(64);

test('topicFor: 64-hex', async () => {
    const t = await topicFor(A, B);
    assert.match(t, /^[0-9a-f]{64}$/);
});

test('topicFor: simetris (urutan argumen tak berpengaruh)', async () => {
    assert.equal(await topicFor(A, B), await topicFor(B, A));
});

test('topicFor: = sha256(pasangan terurut join ":")', async () => {
    const expected = sha256Fallback(new TextEncoder().encode([A, B].sort().join(':')));
    assert.equal(await topicFor(A, B), expected);
});

test('topicFor: pasangan beda → topic beda', async () => {
    const C = 'c'.repeat(64);
    assert.notEqual(await topicFor(A, B), await topicFor(A, C));
});
