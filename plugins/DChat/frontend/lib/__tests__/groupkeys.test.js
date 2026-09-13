// Unit test lib/groupkeys.js — sentinel rotasi kunci grup `dchat:groupkey:`.
// Yang dijaga di sini bukan format demi format: payload ini membawa KUNCI ENKRIPSI, jadi tiap
// penerimaan yang keliru berarti percakapan grup jadi tak terbaca (atau lebih buruk, terbaca
// oleh orang yang baru saja dikeluarkan).

import test from 'node:test';
import assert from 'node:assert/strict';
import { encodeGroupKey, parseGroupKey } from '../groupkeys.js';

const TOPIC = 'a'.repeat(64);
const KEY = 'b'.repeat(64);
const M1 = 'c'.repeat(64);

// Node tak punya btoa/atob global di semua versi yang dipakai repo ini — sediakan seperti
// browser supaya lib-nya diuji apa adanya, tanpa cabang khusus test.
globalThis.btoa ||= (s) => Buffer.from(s, 'binary').toString('base64');
globalThis.atob ||= (s) => Buffer.from(s, 'base64').toString('binary');

test('round-trip membawa topic, epoch, kunci, dan sisa anggota', () => {
    const enc = encodeGroupKey({ topic: TOPIC, epoch: 3, keyHex: KEY, members: [M1] });
    assert.ok(enc.startsWith('dchat:groupkey:'));
    assert.deepEqual(parseGroupKey(enc), { topic: TOPIC, epoch: 3, keyHex: KEY, members: [M1] });
});

test('teks biasa dan sentinel lain bukan rotasi', () => {
    assert.equal(parseGroupKey('halo biasa'), null);
    assert.equal(parseGroupKey(null), null);
    // Undangan TIDAK boleh ikut terbaca sbg rotasi — sentinelnya sengaja dibedakan.
    assert.equal(parseGroupKey('dchat:invite:' + globalThis.btoa('{}')), null);
});

test('payload rusak ditolak, bukan ditebak', () => {
    const bad = (o) => 'dchat:groupkey:' + globalThis.btoa(JSON.stringify(o));
    assert.equal(parseGroupKey(bad({ topic: 'xx', epoch: 1, keyHex: KEY })), null, 'topic bukan hex32');
    assert.equal(parseGroupKey(bad({ topic: TOPIC, epoch: 1, keyHex: 'nope' })), null, 'kunci bukan hex32');
    assert.equal(parseGroupKey(bad({ topic: TOPIC, keyHex: KEY })), null, 'tanpa epoch');
    assert.equal(parseGroupKey(bad({ topic: TOPIC, epoch: 1.5, keyHex: KEY })), null, 'epoch pecahan');
    assert.equal(parseGroupKey('dchat:groupkey:bukan-base64!!'), null);
});

test('epoch 0 ditolak — itu epoch grup awal, bukan hasil rotasi', () => {
    const enc = 'dchat:groupkey:' + globalThis.btoa(JSON.stringify({ topic: TOPIC, epoch: 0, keyHex: KEY }));
    assert.equal(parseGroupKey(enc), null);
});

test('anggota yang bukan hex32 disaring, bukan membatalkan seluruh payload', () => {
    const enc = 'dchat:groupkey:' + globalThis.btoa(JSON.stringify({
        topic: TOPIC, epoch: 2, keyHex: KEY, members: [M1, 'sampah'],
    }));
    assert.deepEqual(parseGroupKey(enc).members, [M1]);
});
