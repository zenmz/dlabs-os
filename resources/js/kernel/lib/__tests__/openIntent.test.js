// node --test — how the kernel routes an open_intent.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { resolveIntent } from '../openIntent.js';

test('core.tasks opens the task dialog on the given task', () => {
    assert.deepEqual(resolveIntent({ slug: 'core.tasks', args: { task: 42 } }), { kind: 'tasks', taskId: 42 });
    assert.deepEqual(resolveIntent({ slug: 'core.tasks' }), { kind: 'tasks', taskId: null });
});

test('a bad task id still opens the dialog, without focusing a task', () => {
    for (const task of ['42', -1, 0, 1.5, null]) {
        assert.deepEqual(resolveIntent({ slug: 'core.tasks', args: { task } }), { kind: 'tasks', taskId: null });
    }
});

test('a plugin slug opens that plugin window with the args', () => {
    assert.deepEqual(resolveIntent({ slug: 'dproject', args: { task: 'T-1' } }), { kind: 'window', pluginSlug: 'dproject', args: { task: 'T-1' } });
    assert.deepEqual(resolveIntent({ slug: 'dcode', args: [1] }), { kind: 'window', pluginSlug: 'dcode', args: {} });
});

test('unknown kernel slugs and malformed intents open nothing', () => {
    for (const intent of [null, 'core.tasks', {}, { slug: 'core.other' }, { slug: '../x' }, { slug: 'A' }, { slug: 7 }]) {
        assert.equal(resolveIntent(intent), null);
    }
});
