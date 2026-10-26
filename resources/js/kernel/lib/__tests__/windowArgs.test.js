// node --test — args baru untuk window yang sudah terbuka (ctx.window.onArgs).
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { cloneWindowArgs, createWindowArgsChannel, restoredWindowArgs } from '../windowArgs.js';

test('args sampai ke listener window itu saja', () => {
    const channel = createWindowArgsChannel();
    const a = [];
    const b = [];
    channel.subscribe('w1', (args) => a.push(args));
    channel.subscribe('w2', (args) => b.push(args));

    channel.deliver('w1', { projectUid: 'P' });

    assert.deepEqual(a, [{ projectUid: 'P' }]);
    assert.deepEqual(b, []);
});

test('args yang sama dikirim dua kali tetap sampai dua kali', () => {
    const channel = createWindowArgsChannel();
    const got = [];
    channel.subscribe('w1', (args) => got.push(args));

    channel.deliver('w1', { x: 1 });
    channel.deliver('w1', { x: 1 });

    assert.equal(got.length, 2);
});

test('pelepas langganan menghentikan kiriman dan membersihkan entri', () => {
    const channel = createWindowArgsChannel();
    const got = [];
    const off = channel.subscribe('w1', (args) => got.push(args));
    off();
    off();

    channel.deliver('w1', { x: 1 });

    assert.deepEqual(got, []);
    assert.equal(channel.count('w1'), 0);
});

test('clear membuang semua listener window yang ditutup', () => {
    const channel = createWindowArgsChannel();
    const got = [];
    channel.subscribe('w1', (args) => got.push(args));
    channel.subscribe('w1', (args) => got.push(args));
    assert.equal(channel.count('w1'), 2);

    channel.clear('w1');
    channel.deliver('w1', { x: 1 });

    assert.deepEqual(got, []);
    assert.equal(channel.count('w1'), 0);
});

test('listener yang melempar tak menghalangi listener lain', (t) => {
    t.mock.method(console, 'warn', () => {});
    const channel = createWindowArgsChannel();
    const got = [];
    channel.subscribe('w1', () => {
        throw new Error('rusak');
    });
    channel.subscribe('w1', (args) => got.push(args));

    channel.deliver('w1', null);

    assert.deepEqual(got, [null]);
});

test('listener yang melepas diri saat dipanggil tak mengacaukan putaran itu', () => {
    const channel = createWindowArgsChannel();
    const got = [];
    const off = channel.subscribe('w1', () => {
        got.push('a');
        off();
    });
    channel.subscribe('w1', () => got.push('b'));

    channel.deliver('w1', {});
    channel.deliver('w1', {});

    assert.deepEqual(got, ['a', 'b', 'b']);
});

test('callback bukan fungsi diabaikan', () => {
    const channel = createWindowArgsChannel();
    const off = channel.subscribe('w1', null);
    assert.equal(channel.count('w1'), 0);
    off();
});

test('args disalin dan dibekukan, objek pemanggil tak ikut terbagi', () => {
    const original = { projectUid: 'P', nested: { ids: [1, 2] } };
    const copy = cloneWindowArgs(original);

    assert.deepEqual(copy, original);
    assert.notEqual(copy, original);
    assert.notEqual(copy.nested, original.nested);
    assert.ok(Object.isFrozen(copy));
    assert.ok(Object.isFrozen(copy.nested.ids));
    original.projectUid = 'X';
    assert.equal(copy.projectUid, 'P');
    assert.ok(!Object.isFrozen(original));
});

test('undefined dan null diteruskan apa adanya', () => {
    assert.equal(cloneWindowArgs(undefined), undefined);
    assert.equal(cloneWindowArgs(null), null);
});

test('hanya objek polos atau array; sisanya ditolak tanpa melempar', (t) => {
    const warned = t.mock.method(console, 'warn', () => {});
    for (const args of ['abc', 0, false, 42, new Date(), new Map(), new (class Foo {})()]) {
        assert.equal(cloneWindowArgs(args), undefined);
    }
    assert.equal(warned.mock.callCount(), 7);
    assert.deepEqual(cloneWindowArgs([1, { a: 2 }]), [1, { a: 2 }]);
    assert.deepEqual(cloneWindowArgs(Object.assign(Object.create(null), { a: 1 })), { a: 1 });
});

test('Proxy (pola $state) jatuh ke salinan JSON, bukan dibuang', () => {
    const state = new Proxy({ projectUid: 'P', nested: new Proxy({ ids: [1] }, {}) }, {});
    const copy = cloneWindowArgs(state);
    assert.deepEqual(copy, { projectUid: 'P', nested: { ids: [1] } });
    assert.ok(Object.isFrozen(copy.nested));
});

test('fungsi di dalam args dibuang seperti saat persist', () => {
    assert.deepEqual(cloneWindowArgs({ a: 1, onDone: () => {} }), { a: 1 });
});

test('args yang tak bisa diserialisasi sama sekali ditolak', (t) => {
    const warned = t.mock.method(console, 'warn', () => {});
    const cyclic = { a: () => {} };
    cyclic.self = cyclic;
    assert.equal(cloneWindowArgs(cyclic), undefined);
    assert.equal(warned.mock.callCount(), 1);
});

test('args dari layout tersimpan disaring dan dibekukan', () => {
    const restored = restoredWindowArgs({ projectId: 7, list: [1] });
    assert.ok(Object.isFrozen(restored));
    assert.ok(Object.isFrozen(restored.list));
    for (const value of [undefined, null, 'x', 3, true]) assert.equal(restoredWindowArgs(value), null);
});
