// node --test — new args for an already open window (ctx.window.onArgs).
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { cloneWindowArgs, createWindowArgsChannel, restoredWindowArgs } from '../windowArgs.js';

test('args reach only the target window listener', () => {
    const channel = createWindowArgsChannel();
    const a = [];
    const b = [];
    channel.subscribe('w1', (args) => a.push(args));
    channel.subscribe('w2', (args) => b.push(args));

    channel.deliver('w1', { projectUid: 'P' });

    assert.deepEqual(a, [{ projectUid: 'P' }]);
    assert.deepEqual(b, []);
});

test('the same args sent twice arrive twice', () => {
    const channel = createWindowArgsChannel();
    const got = [];
    channel.subscribe('w1', (args) => got.push(args));

    channel.deliver('w1', { x: 1 });
    channel.deliver('w1', { x: 1 });

    assert.equal(got.length, 2);
});

test('unsubscribe stops delivery and cleans up the entry', () => {
    const channel = createWindowArgsChannel();
    const got = [];
    const off = channel.subscribe('w1', (args) => got.push(args));
    off();
    off();

    channel.deliver('w1', { x: 1 });

    assert.deepEqual(got, []);
    assert.equal(channel.count('w1'), 0);
});

test('clear drops all listeners of a closed window', () => {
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

test('a throwing listener does not block other listeners', (t) => {
    t.mock.method(console, 'warn', () => {});
    const channel = createWindowArgsChannel();
    const got = [];
    channel.subscribe('w1', () => {
        throw new Error('broken');
    });
    channel.subscribe('w1', (args) => got.push(args));

    channel.deliver('w1', null);

    assert.deepEqual(got, [null]);
});

test('a listener that unsubscribes itself while called does not disturb the round', () => {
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

test('non-function callbacks are ignored', () => {
    const channel = createWindowArgsChannel();
    const off = channel.subscribe('w1', null);
    assert.equal(channel.count('w1'), 0);
    off();
});

test('args are copied and frozen, the caller object is not shared', () => {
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

test('undefined and null are passed through as-is', () => {
    assert.equal(cloneWindowArgs(undefined), undefined);
    assert.equal(cloneWindowArgs(null), null);
});

test('only plain objects or arrays; the rest is rejected without throwing', (t) => {
    const warned = t.mock.method(console, 'warn', () => {});
    for (const args of ['abc', 0, false, 42, new Date(), new Map(), new (class Foo {})()]) {
        assert.equal(cloneWindowArgs(args), undefined);
    }
    assert.equal(warned.mock.callCount(), 7);
    assert.deepEqual(cloneWindowArgs([1, { a: 2 }]), [1, { a: 2 }]);
    assert.deepEqual(cloneWindowArgs(Object.assign(Object.create(null), { a: 1 })), { a: 1 });
});

test('Proxy ($state pattern) falls back to a JSON copy instead of being dropped', () => {
    const state = new Proxy({ projectUid: 'P', nested: new Proxy({ ids: [1] }, {}) }, {});
    const copy = cloneWindowArgs(state);
    assert.deepEqual(copy, { projectUid: 'P', nested: { ids: [1] } });
    assert.ok(Object.isFrozen(copy.nested));
});

test('functions inside args are dropped as on persist', () => {
    assert.deepEqual(cloneWindowArgs({ a: 1, onDone: () => {} }), { a: 1 });
});

test('args that cannot be serialized at all are rejected', (t) => {
    const warned = t.mock.method(console, 'warn', () => {});
    const cyclic = { a: () => {} };
    cyclic.self = cyclic;
    assert.equal(cloneWindowArgs(cyclic), undefined);
    assert.equal(warned.mock.callCount(), 1);
});

test('args from a stored layout are filtered and frozen', () => {
    const restored = restoredWindowArgs({ projectId: 7, list: [1] });
    assert.ok(Object.isFrozen(restored));
    assert.ok(Object.isFrozen(restored.list));
    for (const value of [undefined, null, 'x', 3, true]) assert.equal(restoredWindowArgs(value), null);
});
