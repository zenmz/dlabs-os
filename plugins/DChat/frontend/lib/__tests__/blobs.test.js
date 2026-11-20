// Runner: `node --test` (built in, zero dependencies).
//
// Covers behavior live tests always miss due to a race: bytes almost always land first, so 'missing'
// (the "waiting for sender" placeholder in MessageBubble) and re-pull on peer online are never exercised.
// The status map must also be REPLACED on every change, or legacy-mode MessageBubble does not re-render.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createBlobTracker } from '../blobs.js';

/** Tracker + mock svc. `pulls` records pullFile; `identitas` records each new map object. */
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

test('ensureBlob pulls once then marks ready', async () => {
    const h = mk();
    await h.tracker.ensureBlob(msg('peer-a', 'id1'));
    assert.deepEqual(h.pulls, [{ peer: 'peer-a', id: 'id1' }]);
    assert.equal(h.state.id1, 'ready');
});

test('every status change installs a NEW map (needed for legacy-mode re-render)', async () => {
    const h = mk();
    await h.tracker.ensureBlob(msg('peer-a', 'id1')); // pending → ready = 2 new maps
    assert.equal(h.identitas.size, 3); // initial + pending + ready
    for (const peta of h.identitas) assert.equal(typeof peta, 'object');
});

test('pull failure → missing (does not throw), for both {ok:false} and exception', async () => {
    const a = mk({ pull: () => ({ ok: false, reason: 'unreachable' }) });
    await a.tracker.ensureBlob(msg('peer-a', 'id1'));
    assert.equal(a.state.id1, 'missing');

    const b = mk({ pull: () => { throw new Error('daemon mati'); } });
    await b.tracker.ensureBlob(msg('peer-a', 'id2'));
    assert.equal(b.state.id2, 'missing');
});

test('ensureBlob does not pull for localUrl, no id, pending, or ready', async () => {
    // localUrl = bytes we sent ourselves, already in browser memory.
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

test('mediaSrc: missing → empty, ready → cache-bust, localUrl wins', () => {
    const h = mk({ state: { id1: 'missing', id2: 'ready', id4: 'pending' } });
    assert.equal(h.tracker.mediaSrc({ id: 'id1' }), '');
    assert.equal(h.tracker.mediaSrc({ id: 'id2' }), '/api/p2p/blobs/id2?v=r');
    assert.equal(h.tracker.mediaSrc({ id: 'id3' }), '/api/p2p/blobs/id3'); // not pulled yet
    // 'pending' WITHOUT `?v=r`: cache-bust is only for freshly landed bytes; the UI renders no media element while pending.
    assert.equal(h.tracker.mediaSrc({ id: 'id4' }), '/api/p2p/blobs/id4');
    assert.equal(h.tracker.mediaSrc({ id: 'id1', localUrl: 'blob:xyz' }), 'blob:xyz');
    assert.equal(h.tracker.mediaSrc({ name: 'x.png' }), '');
    assert.equal(h.tracker.mediaSrc(null), '');
});

test('blobStatus only for files with an id', () => {
    const h = mk({ state: { id1: 'missing' } });
    assert.equal(h.tracker.blobStatus({ id: 'id1' }), 'missing');
    assert.equal(h.tracker.blobStatus({ id: 'id9' }), undefined);
    assert.equal(h.tracker.blobStatus({ name: 'x.png' }), undefined);
    assert.equal(h.tracker.blobStatus(null), undefined);
});

test('retryBlob opens the gate even when status is missing', async () => {
    const h = mk({ state: { id1: 'missing' } });
    h.tracker.retryBlob(msg('peer-a', 'id1'));
    await tunggu();
    assert.deepEqual(h.pulls, [{ peer: 'peer-a', id: 'id1' }]);
    assert.equal(h.state.id1, 'ready');
});

test('markReady marks bytes that landed via a daemon event', () => {
    const h = mk();
    h.tracker.markReady('id1');
    assert.equal(h.state.id1, 'ready');
    const sebelum = h.state;
    h.tracker.markReady(undefined);
    assert.equal(h.state, sebelum); // no id: do not create a new map
});

test('retryMissingBlobsFrom only pulls missing files of that peer, across topics', async () => {
    const state = {
        a1: 'missing',   // peer-a, topic 1 → pulled
        a2: 'ready',     // peer-a but already present → leave alone
        a3: 'missing',   // peer-a, topic 2 → pulled (proves cross-topic)
        b1: 'missing',   // OTHER peer → peer-a coming online does not help
        a4: 'missing',   // peer-a but has localUrl → no pull needed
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

test('retryMissingBlobsFrom pulls exactly once per id even when called repeatedly', async () => {
    const m = msg('peer-a', 'a1');
    const h = mk({ state: { a1: 'missing' }, messages: [[m, m]] }); // same id appears twice
    h.tracker.retryMissingBlobsFrom('peer-a');
    h.tracker.retryMissingBlobsFrom('peer-a'); // duplicate presence (flap) must not double pulls
    await tunggu();
    assert.equal(h.pulls.length, 1);
});
