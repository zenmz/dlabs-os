// node --test — edits live in their own key and win over a re-put of the original message.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { editKey, editedText, parseEditKey, withEdit } from '../edit.js';
import { createDchatService, crdtHistory } from '../../service.js';

const ME = 'aa'.repeat(32);

test('edit key round-trips and foreign or broken keys are ignored', () => {
    assert.deepEqual(parseEditKey(editKey('abc', 12)), { author: 'abc', ts: 12 });
    for (const k of ['msg:abc:12', 'edit:abc', 'edit:abc:x', null]) assert.equal(parseEditKey(k), null);
});

test('editedText reads text only from an object', () => {
    assert.equal(editedText({ text: '' }), '');
    assert.equal(editedText('x'), null);
    assert.equal(editedText(null), null);
});

test('an edit never revives a deleted or system message', () => {
    assert.deepEqual(withEdit({ deleted: true }, 'x'), { deleted: true });
    assert.deepEqual(withEdit({ text: 'a', sys: {} }, 'x'), { text: 'a', sys: {} });
});

test('a re-put original does not undo the edit, whichever key comes first', async () => {
    const fold = (entries) => crdtHistory({ doc: () => ({ entries: async () => entries }) }, 't', async () => ME);
    const msg = { [`msg:${ME}:1`]: { text: 'old' } };
    const edit = { [`edit:${ME}:1`]: { text: 'new' } };
    for (const e of [{ ...msg, ...edit }, { ...edit, ...msg }]) {
        const [m] = await fold(e);
        assert.equal(m.text, 'new');
        assert.equal(m.edited, true);
    }
});

test('editMessage writes the edit key and msg together', async () => {
    const puts = [];
    const doc = {
        get: async () => ({ text: 'old', replyTo: { author: 'x', ts: 1 } }),
        putMany: async (e) => puts.push(...e),
    };
    await createDchatService({ identity: async () => ME, doc: () => doc }).editMessage('t', 5, 'new');
    const by = Object.fromEntries(puts.map((p) => [p.key, p.value]));
    assert.equal(by[`edit:${ME}:5`].text, 'new');
    assert.deepEqual(by[`msg:${ME}:5`], { text: 'new', replyTo: { author: 'x', ts: 1 }, edited: true });
});

test('a large catch-up stays within the daemon limit of 100 entries per write', async () => {
    const sizes = [];
    const doc = { putMany: async (entries) => sizes.push(entries.length) };
    const svc = createDchatService({ identity: async () => ME, doc: () => doc });
    await Promise.all(Array.from({ length: 250 }, (_, i) => svc.markDelivered('t', 'b', i + 1)));
    assert.deepEqual(sizes, [100, 100, 50]);
});

test('delivered receipts are written together, and read still wins', async () => {
    const calls = [];
    const doc = {
        put: async (key, value) => calls.push([{ key, value }]),
        putMany: async (entries) => calls.push(entries),
    };
    const svc = createDchatService({ identity: async () => ME, doc: () => doc });
    const waits = [1, 2, 3, 1].map((ts) => svc.markDelivered('t', 'b', ts));
    await svc.markRead('t', 'b', 3);
    await Promise.all(waits);
    const delivered = calls.filter((c) => c.some((e) => e.value === 'delivered'));
    assert.equal(delivered.length, 1);
    assert.deepEqual(delivered[0].map((e) => e.key), [`receipt:${ME}:b:1`, `receipt:${ME}:b:2`]);
});
