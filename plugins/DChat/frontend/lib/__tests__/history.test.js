// Test `crdtHistory()` (lives in ../../service.js): the order and uniqueness of messages the user sees.
// Its two failures throw no error: duplicates from the doc+mailbox dual-carry, and wrong order from a skewed
// sender clock. The kernel does not order messages, so order is guarded only here.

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

test('a sender clock a day behind still sits at its ts position', async () => {
    // A message that arrives last but has a much older ts shows up above, not below.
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
    assert.equal(out.length, 2, 'if this becomes 1, the fold is silently merging by TEXT, which is worse');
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
    assert.equal(punyanya.status, undefined, 'status of other people\'s messages is not our receipt\'s business');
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
    assert.equal(out[0].text, '', 'a file message has no text, and that is no reason to hide it');
});

const KETIGA = 'cc'.repeat(32);

test('a read receipt applies cumulatively to older own messages', async () => {
    const out = await riwayat({
        [`msg:${AKU}:1000`]: { text: 'satu' },
        [`msg:${AKU}:2000`]: { text: 'dua' },
        [`msg:${AKU}:3000`]: { text: 'tiga' },
        [`receipt:${DIA}:${AKU}:2000`]: 'read',
    });
    assert.deepEqual(out.map((m) => m.readBy.has(DIA)), [true, true, false]);
});

test('recipients per message are recorded for group message info', async () => {
    const out = await riwayat({
        [`msg:${AKU}:1000`]: { text: 'halo grup' },
        [`receipt:${DIA}:${AKU}:1000`]: 'delivered',
        [`receipt:${KETIGA}:${AKU}:1000`]: 'delivered',
    });
    assert.deepEqual([...out[0].deliveredBy].sort(), [DIA, KETIGA].sort());
    assert.equal(out[0].status, 'delivered');
});

test('a group system message carries the sys field', async () => {
    const out = await riwayat({
        [`msg:${DIA}:1000`]: { text: '➕ menambahkan Cici ke grup', sys: { type: 'add', members: [KETIGA] } },
    });
    assert.deepEqual(out[0].sys, { type: 'add', members: [KETIGA] });
});

test('a del: key carries the deleter claim; an own overwrite marks the message deleted', async () => {
    const ADMIN = 'cc'.repeat(32);
    const out = await riwayat({
        [`msg:${DIA}:1000`]: { text: 'masih ada' },
        [`msg:${DIA}:2000`]: { text: 'dihapus admin' },
        [`del:${DIA}:2000`]: { by: ADMIN },
        [`msg:${AKU}:3000`]: { deleted: true, origin: 'human' },
        [`del:${AKU}:3000`]: { by: AKU },
    });
    assert.deepEqual(out.map((m) => [m.text, m.deletedBy ?? null, m.deleted]), [
        ['masih ada', null, false],
        ['dihapus admin', ADMIN, false],
        ['', AKU, true],
    ]);
});

test('my read receipt per author marks older messages from that author as read by me', async () => {
    const LAIN = 'dd'.repeat(32);
    const out = await riwayat({
        [`msg:${DIA}:1000`]: { text: 'sudah dibaca' },
        [`msg:${DIA}:2000`]: { text: 'batas baca' },
        [`msg:${DIA}:3000`]: { text: 'belum dibaca' },
        [`msg:${LAIN}:1500`]: { text: 'penulis lain tanpa tanda baca' },
        [`msg:${AKU}:2500`]: { text: 'punyaku' },
        [`receipt:${AKU}:${DIA}:2000`]: 'read',
        [`receipt:${DIA}:${AKU}:2500`]: 'read',
    });
    assert.deepEqual(out.map((m) => [m.text, m.readByMe]), [
        ['sudah dibaca', true],
        ['penulis lain tanpa tanda baca', false],
        ['batas baca', true],
        ['punyaku', undefined],
        ['belum dibaca', false],
    ]);
});
