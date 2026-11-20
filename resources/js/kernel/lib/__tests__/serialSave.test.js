// node --test — window layout saves must not overtake each other on the server.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { createSerialSaver } from '../serialSave.js';

function deferredSender(read) {
    const sent = [];
    const pending = [];
    const send = () => {
        sent.push(read());
        return new Promise((resolve) => pending.push(resolve));
    };
    const finishNext = async () => {
        pending.shift()?.();
        await new Promise((r) => setTimeout(r, 0));
    };
    return { send, sent, finishNext };
}

test('the second save waits for the first, then sends the latest state', async () => {
    let state = ['dproject'];
    const sender = deferredSender(() => [...state]);
    const save = createSerialSaver(sender.send);

    save();
    state = [];
    save();
    assert.deepEqual(sender.sent, [['dproject']]);

    await sender.finishNext();
    assert.deepEqual(sender.sent, [['dproject'], []]);
    await sender.finishNext();
});

test('many saves during one in-flight request merge into one follow-up request', async () => {
    let n = 0;
    const sender = deferredSender(() => ++n);
    const save = createSerialSaver(sender.send);

    const first = save();
    save();
    save();
    save();
    await sender.finishNext();
    await sender.finishNext();
    await first;
    assert.deepEqual(sender.sent, [1, 2]);
});

test('a failed request does not lock the saver', async () => {
    let calls = 0;
    const save = createSerialSaver(async () => {
        calls += 1;
        if (calls === 1) throw new Error('jaringan putus');
    });

    await assert.rejects(save());
    await save();
    assert.equal(calls, 2);
});
