// node --test — which window counts as the DChat call answerer.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { isCallHandlerWindow } from '../callWindow.js';

test('main DChat window answers calls', () => {
    assert.ok(isCallHandlerWindow({ pluginSlug: 'dchat', instanceKey: null, args: null }, 'dchat'));
    assert.ok(isCallHandlerWindow({ pluginSlug: 'dchat' }, 'dchat'));
});

test('share and peer-map windows do not count, so calls are not lost when only they are open', () => {
    const share = { pluginSlug: 'dchat', instanceKey: 'share:ab', args: { share: { kind: 'dspec.doc', ref: 'r', nonce: 'ab' } } };
    const peerMap = { pluginSlug: 'dchat', instanceKey: 'peer-map', args: { view: 'peer-map' } };
    assert.equal(isCallHandlerWindow(share, 'dchat'), false);
    assert.equal(isCallHandlerWindow(peerMap, 'dchat'), false);
});

test('main window still carrying share args remains the call answerer', () => {
    assert.ok(isCallHandlerWindow({ pluginSlug: 'dchat', instanceKey: null, args: { share: {} } }, 'dchat'));
});

test('other packages do not count', () => {
    assert.equal(isCallHandlerWindow({ pluginSlug: 'dspec' }, 'dchat'), false);
    assert.equal(isCallHandlerWindow(null, 'dchat'), false);
});
