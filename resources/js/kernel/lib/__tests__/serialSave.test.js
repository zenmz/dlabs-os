// node --test — penyimpanan layout window tak boleh saling salip di server.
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

test('simpan kedua menunggu yang pertama selesai, lalu mengirim state terbaru', async () => {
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

test('banyak simpan selama satu kiriman berjalan dilebur jadi satu kiriman susulan', async () => {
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

test('kiriman gagal tak mengunci penyimpan', async () => {
    let calls = 0;
    const save = createSerialSaver(async () => {
        calls += 1;
        if (calls === 1) throw new Error('jaringan putus');
    });

    await assert.rejects(save());
    await save();
    assert.equal(calls, 2);
});
