// Runner: `node --test` (bawaan, nol dependency).
//
// Yang dikunci di sini adalah perilaku yang di uji live SELALU tertutup balapan: byte
// nyaris selalu keburu mendarat, jadi status 'missing' (pemicu placeholder "menunggu
// pengirim" di MessageBubble) dan tarik-ulang saat peer online tak pernah teruji sendiri
// lewat pemakaian normal. Termasuk syarat mudah terlewat: peta status harus DIGANTI
// objeknya tiap perubahan, karena MessageBubble legacy-mode tak ikut render kalau
// petanya cuma dimutasi.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createBlobTracker } from '../blobs.js';

/** Tracker + mock svc. `pulls` merekam pullFile; `identitas` merekam tiap objek peta baru. */
function mk({ state = {}, messages = [], pull } = {}) {
    const pulls = [];
    let cur = state;
    const identitas = new Set([cur]);
    const svc = {
        fileUrl: (id) => `/api/p2p/blobs/${id}`,
        pullFile: async (peer, id) => {
            pulls.push({ peer, id });
            return pull ? pull(peer, id) : { ok: true };
        },
    };
    const tracker = createBlobTracker({
        svc,
        getState: () => cur,
        setState: (next) => { cur = next; identitas.add(next); },
        messages: () => messages,
    });
    return { tracker, pulls, identitas, get state() { return cur; } };
}

const msg = (author, id, extra = {}) => ({ author, file: { id, name: 'foto.png', ...extra } });
const tunggu = () => new Promise((r) => setImmediate(r));

test('ensureBlob menarik sekali lalu menandai ready', async () => {
    const h = mk();
    await h.tracker.ensureBlob(msg('peer-a', 'id1'));
    assert.deepEqual(h.pulls, [{ peer: 'peer-a', id: 'id1' }]);
    assert.equal(h.state.id1, 'ready');
});

test('tiap perubahan status memasang peta BARU (syarat render ulang legacy-mode)', async () => {
    const h = mk();
    await h.tracker.ensureBlob(msg('peer-a', 'id1')); // pending → ready = 2 peta baru
    assert.equal(h.identitas.size, 3); // awal + pending + ready
    for (const peta of h.identitas) assert.equal(typeof peta, 'object');
});

test('pull gagal → missing (bukan lempar), baik {ok:false} maupun exception', async () => {
    const a = mk({ pull: () => ({ ok: false, reason: 'unreachable' }) });
    await a.tracker.ensureBlob(msg('peer-a', 'id1'));
    assert.equal(a.state.id1, 'missing');

    const b = mk({ pull: () => { throw new Error('daemon mati'); } });
    await b.tracker.ensureBlob(msg('peer-a', 'id2'));
    assert.equal(b.state.id2, 'missing');
});

test('ensureBlob tak menarik untuk localUrl, tanpa id, pending, atau ready', async () => {
    // localUrl = byte kiriman kita sendiri, sudah ada di memori browser.
    const a = mk();
    await a.tracker.ensureBlob(msg('me', 'id1', { localUrl: 'blob:xyz' }));
    assert.deepEqual(a.pulls, []);

    const b = mk();
    await b.tracker.ensureBlob({ author: 'peer-a', file: { name: 'tanpa-id.png' } });
    await b.tracker.ensureBlob({ author: 'peer-a' });
    assert.deepEqual(b.pulls, []);

    const c = mk({ state: { id1: 'pending' } });
    await c.tracker.ensureBlob(msg('peer-a', 'id1'));
    assert.deepEqual(c.pulls, []);
    assert.equal(c.state.id1, 'pending');

    const d = mk({ state: { id1: 'ready' } });
    await d.tracker.ensureBlob(msg('peer-a', 'id1'));
    assert.deepEqual(d.pulls, []);
});

test('mediaSrc: missing → kosong, ready → cache-bust, localUrl menang', () => {
    const h = mk({ state: { id1: 'missing', id2: 'ready', id4: 'pending' } });
    assert.equal(h.tracker.mediaSrc({ id: 'id1' }), '');
    assert.equal(h.tracker.mediaSrc({ id: 'id2' }), '/api/p2p/blobs/id2?v=r');
    assert.equal(h.tracker.mediaSrc({ id: 'id3' }), '/api/p2p/blobs/id3'); // belum ditarik
    // 'pending' TANPA `?v=r`: cache-bust cuma untuk byte yang baru mendarat. UI tak merender
    // elemen media selagi pending (MessageBubble), jadi URL ini memang tak dipakai saat itu.
    assert.equal(h.tracker.mediaSrc({ id: 'id4' }), '/api/p2p/blobs/id4');
    assert.equal(h.tracker.mediaSrc({ id: 'id1', localUrl: 'blob:xyz' }), 'blob:xyz');
    assert.equal(h.tracker.mediaSrc({ name: 'x.png' }), '');
    assert.equal(h.tracker.mediaSrc(null), '');
});

test('blobStatus hanya untuk file ber-id', () => {
    const h = mk({ state: { id1: 'missing' } });
    assert.equal(h.tracker.blobStatus({ id: 'id1' }), 'missing');
    assert.equal(h.tracker.blobStatus({ id: 'id9' }), undefined);
    assert.equal(h.tracker.blobStatus({ name: 'x.png' }), undefined);
    assert.equal(h.tracker.blobStatus(null), undefined);
});

test('retryBlob membuka gerbang walau status missing', async () => {
    const h = mk({ state: { id1: 'missing' } });
    h.tracker.retryBlob(msg('peer-a', 'id1'));
    await tunggu();
    assert.deepEqual(h.pulls, [{ peer: 'peer-a', id: 'id1' }]);
    assert.equal(h.state.id1, 'ready');
});

test('markReady menandai byte yang mendarat lewat event daemon', () => {
    const h = mk();
    h.tracker.markReady('id1');
    assert.equal(h.state.id1, 'ready');
    const sebelum = h.state;
    h.tracker.markReady(undefined);
    assert.equal(h.state, sebelum); // tanpa id: jangan bikin peta baru
});

test('retryMissingBlobsFrom hanya menarik file missing milik peer itu, lintas topic', async () => {
    const state = {
        a1: 'missing',   // peer-a, topic 1 → ditarik
        a2: 'ready',     // peer-a tapi sudah ada → jangan diganggu
        a3: 'missing',   // peer-a, topic 2 → ditarik (bukti lintas topic)
        b1: 'missing',   // peer LAIN → byte-nya tak terbantu peer-a online
        a4: 'missing',   // peer-a tapi punya localUrl → tak perlu ditarik
    };
    const messages = [
        [msg('peer-a', 'a1'), msg('peer-a', 'a2'), msg('peer-b', 'b1'), { author: 'peer-a', text: 'halo' }],
        [msg('peer-a', 'a3'), msg('peer-a', 'a4', { localUrl: 'blob:xyz' })],
    ];
    const h = mk({ state, messages });

    h.tracker.retryMissingBlobsFrom('peer-a');
    await tunggu();

    assert.deepEqual(h.pulls.map((p) => p.id).sort(), ['a1', 'a3']);
    assert.equal(h.state.a1, 'ready');
    assert.equal(h.state.a3, 'ready');
    assert.equal(h.state.a2, 'ready');
    assert.equal(h.state.b1, 'missing');
    assert.equal(h.state.a4, 'missing');
});

test('retryMissingBlobsFrom menarik tepat sekali per id walau dipanggil beruntun', async () => {
    const m = msg('peer-a', 'a1');
    const h = mk({ state: { a1: 'missing' }, messages: [[m, m]] }); // id sama muncul 2x
    h.tracker.retryMissingBlobsFrom('peer-a');
    h.tracker.retryMissingBlobsFrom('peer-a'); // presence ganda (flap) tak boleh menggandakan
    await tunggu();
    assert.equal(h.pulls.length, 1);
});
