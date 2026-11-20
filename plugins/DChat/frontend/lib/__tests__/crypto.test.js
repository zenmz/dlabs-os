// Unit test for lib/crypto.js: pure-JS SHA-256 vs NIST known vectors. Runner: `node --test`.
// In Node `window` is undefined so sha256Hex uses the pure-JS fallback; both paths get tested.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isLockedValue, sha256Fallback, sha256Hex } from '../crypto.js';

const enc = (s) => new TextEncoder().encode(s);

// The kernel ciphertext marker is written with an explicit escape: the leading \x01 byte is invisible when typed literally.
const TERKUNCI = '\u0001dlenc1:2dde97e657c7237c:8ebffd4bf992075c';

test('sha256Fallback: known vector for empty input', () => {
    assert.equal(sha256Fallback(enc('')), 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855');
});

test('sha256Fallback: known vector "abc"', () => {
    assert.equal(sha256Fallback(enc('abc')), 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');
});

test('sha256Fallback: message >55 bytes (needs 2 blocks)', () => {
    // "The quick brown fox jumps over the lazy dog"
    assert.equal(
        sha256Fallback(enc('The quick brown fox jumps over the lazy dog')),
        'd7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592',
    );
});

test('sha256Hex: consistent with fallback in a non-secure environment (Node)', async () => {
    assert.equal(await sha256Hex(enc('abc')), sha256Fallback(enc('abc')));
});

// isLockedValue: after a member is removed and the key rotated, later messages arrive as ciphertext strings;
// without detection `val.text` is undefined and the row renders as an EMPTY bubble.
test('isLockedValue: kernel ciphertext string is recognized', () => {
    assert.equal(isLockedValue(TERKUNCI), true);
});

test('isLockedValue: marker WITHOUT control byte \\u0001 is not kernel ciphertext', () => {
    // If this is ever true, the marker was written without \u0001: a false match that hides still-locked messages.
    assert.equal(isLockedValue('dlenc1:2dde97e657c7237c:8ebffd4bf992075c'), false);
});

test('isLockedValue: open messages & empty values are not considered locked', () => {
    assert.equal(isLockedValue({ text: 'halo', origin: 'human' }), false);
    assert.equal(isLockedValue(null), false);
    assert.equal(isLockedValue(undefined), false);
});

test('isLockedValue: plain text that happens to mention dlenc1 is not locked', () => {
    assert.equal(isLockedValue('lihat penanda dlenc1: di doc.rs'), false);
});
