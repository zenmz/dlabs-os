// lib/windowRole.js: a share request never turns the main window into a share window.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { windowRole, withoutShare } from '../windowRole.js';

test('role comes from instanceKey, not from args', () => {
    assert.equal(windowRole({ instanceKey: null, args: { share: { kind: 'dspec.doc' } } }), 'main');
    assert.equal(windowRole({}), 'main');
    assert.equal(windowRole({ instanceKey: 'share:abc' }), 'share');
    assert.equal(windowRole({ instanceKey: 'peer-map', args: { view: 'peer-map' } }), 'secondary');
    assert.equal(windowRole({ instanceKey: 'sharex' }), 'secondary');
    assert.equal(windowRole(null), 'main');
});

test('withoutShare drops only the share request', () => {
    assert.equal(withoutShare({ share: {} }), null);
    assert.deepEqual(withoutShare({ share: {}, view: 'peer-map' }), { view: 'peer-map' });
    assert.deepEqual(withoutShare({ view: 'peer-map' }), { view: 'peer-map' });
    assert.equal(withoutShare(null), null);
    assert.equal(withoutShare(undefined), null);
});
