import { test } from 'node:test';
import assert from 'node:assert/strict';

class FakeEventSource {
    static last = null;
    constructor(url) { this.url = url; FakeEventSource.last = this; }
    close() {}
    emit(evt) { this.onmessage({ data: JSON.stringify(evt) }); }
}

globalThis.EventSource = FakeEventSource;
globalThis.fetch = async () => ({ ok: true, json: async () => ({}) });

const { p2p } = await import('../kernel/p2p/client.js');
await p2p.ready();
const stream = FakeEventSource.last;

const b64 = (text) => Buffer.from(text).toString('base64');

test('p2p client: app-scoped listeners receive their decoded events', () => {
    const got = {};
    const off = [
        p2p.mailbox('dchat').on((m) => (got.mailbox = m)),
        p2p.doc('t1').subscribe((c) => (got.doc = c)),
        p2p.topic('room').on((bytes) => (got.topic = new TextDecoder().decode(bytes))),
        p2p.feed('dchat').on((e) => (got.feed = e)),
        p2p.feed('dchat').onFork((e) => (got.fork = e)),
    ];

    stream.emit({ type: 'mailbox', app: 'dchat', msg_type: 'text', id: 'm1', payload: '{"body":"hi"}' });
    stream.emit({ type: 'mailbox', app: 'other', msg_type: 'text', id: 'm2', payload: '{}' });
    stream.emit({ type: 'change', topic: 't1', key: 'title', value: '"Plan"' });
    stream.emit({ type: 'topic', topic: 'room', payload: b64('ping') });
    stream.emit({ type: 'feed', app: 'dchat', feed_id: 'f', event_id: 'e', refs: [], seq: 1, sender: 's', payload: b64('{"n":1}') });
    stream.emit({ type: 'feed_fork', feed_id: 'f', seq: 2 });
    off.forEach((unsubscribe) => unsubscribe());

    assert.deepEqual(got.mailbox, { type: 'text', id: 'm1', payload: { body: 'hi' } });
    assert.deepEqual(got.doc, { key: 'title', value: 'Plan' });
    assert.equal(got.topic, 'ping');
    assert.deepEqual(got.feed.payload, { n: 1 });
    assert.equal(got.fork.seq, 2);
});

test('p2p client: a failing listener does not stop subsequent listeners', () => {
    let secondCalled = false;
    const off1 = p2p.mailbox('dchat').on(() => {
        throw new Error('listener boom');
    });
    const off2 = p2p.mailbox('dchat').on(() => {
        secondCalled = true;
    });

    stream.emit({ type: 'mailbox', app: 'dchat', msg_type: 'text', id: 'm3', payload: '{}' });
    off1();
    off2();

    assert.equal(secondCalled, true);
});
