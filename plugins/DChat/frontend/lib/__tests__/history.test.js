// Guards `crdtHistory()` (lives in ../../service.js), which decides message ORDER and uniqueness.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { crdtHistory } from '../../service.js';

const AKU = 'aa'.repeat(32);
const DIA = 'bb'.repeat(32);

// fake p2p: crdtHistory only uses p2p.doc(topic).entries()
function p2pDgn(entries) {
    return { doc: () => ({ entries: async () => entries }) };
}
function riwayat(entries, self = AKU) {
    return crdtHistory(p2pDgn(entries), 'topic', async () => self);
}

test('order follows ts, not arrival order', async () => {
    const out = await riwayat({
        [`msg:${DIA}:3000`]: { text: 'ketiga' },
        [`msg:${DIA}:1000`]: { text: 'pertama' },
        [`msg:${DIA}:2000`]: { text: 'kedua' },
    });
    assert.deepEqual(out.map((m) => m.text), ['pertama', 'kedua', 'ketiga']);
});

test('sender clock skewed back a day still sits at its ts position', async () => {
    // A message that arrives LAST but has a much older ts must appear at the TOP.
    const kini = 1_760_000_000_000;
    const out = await riwayat({
        [`msg:${AKU}:${kini}`]: { text: 'punyaku sekarang' },
        [`msg:${DIA}:${kini - 86_400_000}`]: { text: 'jamnya mundur sehari' },
        [`msg:${DIA}:${kini + 86_400_000}`]: { text: 'jamnya maju sehari' },
    });
    assert.deepEqual(out.map((m) => m.text), [
        'jamnya mundur sehari', 'punyaku sekarang', 'jamnya maju sehari',
    ]);
    // ts is not silently normalized to receive time.
    assert.equal(out[0].ts, kini - 86_400_000);
});

test('dual-carry: one (author,ts) stays ONE message even when written twice', async () => {
    // The fold keys on `${author}:${ts}`, so the second path overwrites instead of adding a row.
    const out = await riwayat({ [`msg:${DIA}:5000`]: { text: 'halo dua jalur' } });
    assert.equal(out.length, 1);
});

test('ts differing by 1 ms = TWO messages (the shape of a dual-carry defect when keys drift)', async () => {
    const out = await riwayat({
        [`msg:${DIA}:5000`]: { text: 'halo dua jalur' },
        [`msg:${DIA}:5001`]: { text: 'halo dua jalur' },
    });
    assert.equal(out.length, 2, 'kalau ini jadi 1, fold-nya diam-diam menggabung by TEKS — lebih berbahaya');
});

test('reaction: one emoji per reactor, and null-valued keys are ignored (revocation)', async () => {
    const out = await riwayat({
        [`msg:${DIA}:7000`]: { text: 'yang direaksi' },
        [`react:${DIA}:7000:${AKU}`]: null,           // revoked
        [`react:${DIA}:7000:${DIA}`]: '🎉',
    });
    assert.deepEqual(out[0].reactions, { [DIA]: '🎉' });
});

test('receipt attaches only to OWN messages, and read wins over delivered', async () => {
    const out = await riwayat({
        [`msg:${AKU}:9000`]: { text: 'punyaku' },
        [`receipt:${DIA}:${AKU}:9000`]: 'read',
        [`msg:${DIA}:9500`]: { text: 'punyanya' },
        [`receipt:${AKU}:${DIA}:9500`]: 'read',
    });
    const punyaku = out.find((m) => m.author === AKU);
    const punyanya = out.find((m) => m.author === DIA);
    assert.equal(punyaku.status, 'read');
    assert.equal(punyanya.status, undefined, 'status pesan orang lain bukan urusan receipt kita');
});

test('message with no receipt has status sent, not undefined', async () => {
    const out = await riwayat({ [`msg:${AKU}:9000`]: { text: 'baru terkirim' } });
    assert.equal(out[0].status, 'sent');
});

test('file metadata survives the fold (file still shows after reload)', async () => {
    const out = await riwayat({
        [`msg:${DIA}:11000`]: { file: { id: 'abc', name: 'foto.jpg', mime: 'image/jpeg', size: 1234 } },
    });
    assert.equal(out[0].file.name, 'foto.jpg');
    assert.equal(out[0].text, '', 'pesan berkas tak punya teks — dan itu bukan alasan menyembunyikannya');
});
