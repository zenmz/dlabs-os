import { test } from 'node:test';
import assert from 'node:assert/strict';
import { insertSorted, indexList, findOwnEcho, msgKey } from '../thread.js';

const ME = 'a'.repeat(64);
const PEER = 'b'.repeat(64);
const msg = (author, ts, extra = {}) => ({ author, server_ts: ts, sent_at: ts, ...extra });

test('insertSorted appends the newest message at the end', () => {
    const list = [msg(PEER, 1), msg(PEER, 2)];
    assert.equal(insertSorted(list, msg(PEER, 3)), 2);
    assert.deepEqual(list.map((m) => m.server_ts), [1, 2, 3]);
});

test('insertSorted places a late-arriving older message in its slot', () => {
    const list = [msg(PEER, 10), msg(PEER, 30)];
    insertSorted(list, msg(ME, 20));
    insertSorted(list, msg(ME, 5));
    assert.deepEqual(list.map((m) => m.server_ts), [5, 10, 20, 30]);
});

test('insertSorted matches a stable sort for equal timestamps', () => {
    const first = msg(PEER, 10, { id: 'first' });
    const second = msg(ME, 10, { id: 'second' });
    const list = [first, msg(PEER, 20)];
    insertSorted(list, second);
    assert.deepEqual(list.map((m) => m.id ?? m.server_ts), ['first', 'second', 20]);
});

test('insertSorted orders pending messages by sent_at', () => {
    const list = [msg(PEER, 10)];
    insertSorted(list, { author: ME, sent_at: 15, _pending: true });
    insertSorted(list, msg(PEER, 12));
    assert.deepEqual(list.map((m) => m.server_ts ?? m.sent_at), [10, 12, 15]);
});

test('indexList skips messages without a server identity', () => {
    const idx = indexList([msg(PEER, 1), { author: ME, sent_at: 2, _pending: true }]);
    assert.equal(idx.size, 1);
    assert.ok(idx.has(msgKey(PEER, 1)));
});

test('findOwnEcho prefers the message whose send already returned that ts', () => {
    const a = { author: ME, text: 'ok', _pending: true, status: 'queued', server_ts: 100 };
    const b = { author: ME, text: 'ok', _pending: true, status: 'queued', server_ts: 200 };
    assert.equal(findOwnEcho([a, b], ME, 200, 'ok'), b);
});

test('findOwnEcho does not pin a resend echo onto the earlier failed bubble', () => {
    const failed = { author: ME, text: 'ok', _pending: true, status: 'failed' };
    const resend = { author: ME, text: 'ok', _pending: true, status: 'sending' };
    assert.equal(findOwnEcho([failed, resend], ME, 300, 'ok'), resend);
});

test('findOwnEcho still reconciles a failed send the daemon actually stored', () => {
    const failed = { author: ME, text: 'halo', _pending: true, status: 'failed' };
    assert.equal(findOwnEcho([failed], ME, 300, 'halo'), failed);
});

test('findOwnEcho ignores messages already echoed or holding another ts', () => {
    const echoed = { author: ME, text: 'ok', _pending: true, _echoed: true, server_ts: 100 };
    const other = { author: ME, text: 'ok', _pending: true, status: 'queued', server_ts: 150 };
    assert.equal(findOwnEcho([echoed, other], ME, 300, 'ok'), null);
});
