// Unit test lib/crypto.js — SHA-256 murni-JS vs known-vector NIST. Runner: `node --test`
// (bawaan, nol dependency). Di Node `window` undefined → sha256Hex jatuh ke fallback murni-JS,
// jadi keduanya teruji sekaligus.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isLockedValue, sha256Fallback, sha256Hex } from '../crypto.js';

const enc = (s) => new TextEncoder().encode(s);

// Penanda ciphertext kernel ditulis dengan escape eksplisit di sini — byte \x01 di depannya
// tak terlihat kalau diketik apa adanya, dan justru byte itulah yang dijaga test ini.
const TERKUNCI = '\u0001dlenc1:2dde97e657c7237c:8ebffd4bf992075c';

test('sha256Fallback: known vector kosong', () => {
    assert.equal(sha256Fallback(enc('')), 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855');
});

test('sha256Fallback: known vector "abc"', () => {
    assert.equal(sha256Fallback(enc('abc')), 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');
});

test('sha256Fallback: pesan >55 byte (butuh 2 blok)', () => {
    // "The quick brown fox jumps over the lazy dog"
    assert.equal(
        sha256Fallback(enc('The quick brown fox jumps over the lazy dog')),
        'd7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592',
    );
});

test('sha256Hex: konsisten dgn fallback di lingkungan non-secure (Node)', async () => {
    assert.equal(await sha256Hex(enc('abc')), sha256Fallback(enc('abc')));
});

// — isLockedValue: pesan yang tak ada kuncinya —
// Sesudah anggota dikeluarkan & kunci dirotasi, pesan berikutnya sampai ke node dia sebagai
// string ciphertext. Tanpa deteksi ini `val.text` cuma undefined dan barisnya tampil sebagai
// gelembung KOSONG — hilang tanpa sebab di mata pembaca.
test('isLockedValue: string ciphertext kernel dikenali', () => {
    assert.equal(isLockedValue(TERKUNCI), true);
});

test('isLockedValue: penanda TANPA byte kontrol \\u0001 bukan ciphertext kernel', () => {
    // Kalau ini pernah jadi true, berarti penandanya ditulis tanpa \u0001 — salah-cocok yang
    // bikin uji hijau padahal pesan sebenarnya masih terkunci.
    assert.equal(isLockedValue('dlenc1:2dde97e657c7237c:8ebffd4bf992075c'), false);
});

test('isLockedValue: pesan terbuka & nilai kosong tidak dianggap terkunci', () => {
    assert.equal(isLockedValue({ text: 'halo', origin: 'human' }), false);
    assert.equal(isLockedValue(null), false);
    assert.equal(isLockedValue(undefined), false);
});

test('isLockedValue: teks biasa yang kebetulan menyebut dlenc1 tidak terkunci', () => {
    assert.equal(isLockedValue('lihat penanda dlenc1: di doc.rs'), false);
});
