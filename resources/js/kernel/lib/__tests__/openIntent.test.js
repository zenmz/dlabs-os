// node --test — how the kernel routes an open_intent.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { resolveIntent } from '../openIntent.js';

test('a plugin slug opens that plugin window with the args', () => {
    assert.deepEqual(resolveIntent({ slug: 'dproject', args: { task: 'T-1' } }), { kind: 'window', pluginSlug: 'dproject', args: { task: 'T-1' } });
    assert.deepEqual(resolveIntent({ slug: 'dcode', args: [1] }), { kind: 'window', pluginSlug: 'dcode', args: {} });
});

test('dotted kernel slugs and malformed intents open nothing', () => {
    for (const intent of [null, 'core.tasks', {}, { slug: 'core.tasks' }, { slug: 'core.other' }, { slug: '../x' }, { slug: 'A' }, { slug: 7 }]) {
        assert.equal(resolveIntent(intent), null);
    }
});
