// Runner: `node --test`. DChat's boot-time notifiers against a fake ctx.
import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { readable, writable } from 'svelte/store';
import { writeNotifyDirectory, writeNotifyPrefs } from '../chatNotify.js';

const memory = new Map();
globalThis.localStorage = {
    getItem: (k) => (memory.has(k) ? memory.get(k) : null),
    setItem: (k, v) => memory.set(k, String(v)),
    removeItem: (k) => memory.delete(k),
};
globalThis.document = { visibilityState: 'visible', hasFocus: () => false };

const { startMessageNotify, reportViewingConversation, releaseViewingConversation } = await import('../../notify/messages.js');
const { startCallNotify, takePendingCallOffer } = await import('../../notify/calls.js');

function fakeCtx({ permission = 'granted', presented = { toast: true, os: false, sound: true }, windows = [], focused = false } = {}) {
    const handlers = { mailbox: {}, on: {} };
    const sent = [];
    const filters = [];
    const opened = [];
    return {
        handlers, sent, filters, opened,
        t: readable((key, params) => (params ? `${key}:${JSON.stringify(params)}` : key)),
        p2p: {
            mailbox: (label) => ({ on: (cb) => { handlers.mailbox[label] = cb; return () => delete handlers.mailbox[label]; } }),
            on: (type, cb) => { handlers.on[type] = cb; return () => delete handlers.on[type]; },
        },
        notify: {
            send: async (n) => { sent.push(n); return n.transient ? { id: null, created: false, presented } : { id: 'x', created: true }; },
            onPresent: (f) => { filters.push(f); return () => {}; },
            permission: () => permission,
        },
        windows: { list: writable(windows), focused: () => readable(focused) },
        openWindow: (o) => opened.push(o),
    };
}

const now = Date.now();
let seq = 0;
const mailboxMsg = (topic = 'topic-a', extra = {}) => ({ type: 'msg', payload: { topic, author: 'ani', ts: now + seq++, text: 'hello', ...extra } });

beforeEach(() => {
    memory.clear();
    writeNotifyDirectory(localStorage, { self: 'me', muted: ['muted-topic'], conversations: { 'topic-a': { title: 'Ani', group: false } }, names: { ani: 'Ani' } });
    writeNotifyPrefs(localStorage, { desktop: true, sound: true, preview: true });
});

test('mailbox messages under the dchat label notify with intent, group and dedupe key', async () => {
    const ctx = fakeCtx();
    const stop = startMessageNotify(ctx);
    assert.equal(typeof ctx.handlers.mailbox.dchat, 'function');

    ctx.handlers.mailbox.dchat(mailboxMsg());
    await Promise.resolve();
    assert.equal(ctx.sent.length, 1);
    const [n] = ctx.sent;
    assert.equal(n.kind, 'message');
    assert.equal(n.group_key, 'topic-a');
    assert.deepEqual(n.intent, { slug: 'dchat', args: { topic: 'topic-a' } });
    assert.equal(n.present, 'auto');
    assert.match(n.dedupe_key, /^topic-a:ani:/);
    stop();
});

test('quiet, muted and own messages do not notify; the same message notifies once', async () => {
    const ctx = fakeCtx();
    startMessageNotify(ctx);
    ctx.handlers.mailbox.dchat(mailboxMsg('muted-topic'));
    ctx.handlers.mailbox.dchat({ type: 'msg', payload: { topic: 'topic-a', author: 'me', ts: now + seq++, text: 'mine' } });
    ctx.handlers.mailbox.dchat(mailboxMsg('topic-a', { sys: 'joined' }));
    const once = mailboxMsg();
    ctx.handlers.mailbox.dchat(once);
    ctx.handlers.mailbox.dchat(once);
    assert.equal(ctx.sent.length, 1);
});

test('reading the conversation suppresses it; another conversation in front is sound only', () => {
    globalThis.document = { visibilityState: 'visible', hasFocus: () => true };
    const ctx = fakeCtx({ focused: true });
    startMessageNotify(ctx);

    reportViewingConversation('w1', 'topic-a');
    ctx.handlers.mailbox.dchat(mailboxMsg('topic-a'));
    assert.equal(ctx.sent.length, 0);

    writeNotifyDirectory(localStorage, { self: 'me', muted: [], conversations: { 'topic-a': { title: 'Ani' }, 'topic-b': { title: 'Budi' } }, names: {} });
    ctx.handlers.mailbox.dchat(mailboxMsg('topic-b'));
    assert.equal(ctx.sent.at(-1).present, 'sound');

    releaseViewingConversation('w1');
    globalThis.document = { visibilityState: 'visible', hasFocus: () => false };
});

test('DChat desktop off means sound only, sound off mutes through the filter', () => {
    writeNotifyPrefs(localStorage, { desktop: false, sound: true, preview: false });
    const ctx = fakeCtx();
    startMessageNotify(ctx);
    ctx.handlers.mailbox.dchat(mailboxMsg());
    assert.equal(ctx.sent.at(-1).present, 'sound');
    assert.equal(ctx.sent.at(-1).body, 'notify.newMessage');

    writeNotifyPrefs(localStorage, { desktop: true, sound: false, preview: true });
    assert.equal(ctx.filters[0]({ kind: 'message' }), 'mute');
    assert.equal(ctx.filters[0]({ kind: 'call' }), 'show');
});

test('doc changes only count for DChat conversations', () => {
    const ctx = fakeCtx();
    startMessageNotify(ctx);
    ctx.handlers.on.change({ topic: 'foreign', key: `msg:ani:${now + seq++}`, value: JSON.stringify({ text: 'x' }) });
    assert.equal(ctx.sent.length, 0);
    ctx.handlers.on.change({ topic: 'topic-a', key: `msg:ani:${now + seq++}`, value: JSON.stringify({ text: 'x' }) });
    assert.equal(ctx.sent.length, 1);
});

test('an incoming call notifies transiently and keeps the offer for the window', async () => {
    const ctx = fakeCtx();
    startCallNotify(ctx);
    const offer = { from: 'peer', data: { t: 'offer', kind: 'voice' } };
    ctx.handlers.on.signal(offer);
    await Promise.resolve();
    const [n] = ctx.sent;
    assert.equal(n.transient, true);
    assert.equal(n.priority, 'high');
    assert.equal(n.meta.duration_ms, 30000);
    assert.equal(ctx.opened.length, 0);
    assert.equal(takePendingCallOffer(), offer);
    assert.equal(takePendingCallOffer(), null);
});

test('a call nobody sees opens the window; an open DChat window handles it itself', async () => {
    const hidden = fakeCtx({ presented: { toast: false, os: false, sound: true } });
    startCallNotify(hidden);
    hidden.handlers.on.signal({ data: { t: 'offer' } });
    await new Promise((r) => setTimeout(r, 0));
    assert.deepEqual(hidden.opened, [{ pluginSlug: 'dchat' }]);

    const noPermission = fakeCtx({ permission: 'denied' });
    startCallNotify(noPermission);
    noPermission.handlers.on.signal({ data: { t: 'offer' } });
    assert.equal(noPermission.sent.length, 0);
    assert.deepEqual(noPermission.opened, [{ pluginSlug: 'dchat' }]);

    const switchedOff = fakeCtx({ presented: { toast: false, os: false, sound: false, off: true } });
    startCallNotify(switchedOff);
    switchedOff.handlers.on.signal({ data: { t: 'offer' } });
    await new Promise((r) => setTimeout(r, 0));
    assert.equal(switchedOff.opened.length, 0);

    const open = fakeCtx({ windows: [{ id: 'w', pluginSlug: 'dchat', instanceKey: null }] });
    startCallNotify(open);
    open.handlers.on.signal({ data: { t: 'offer' } });
    assert.equal(open.sent.length, 0);
    assert.equal(open.opened.length, 0);
});
