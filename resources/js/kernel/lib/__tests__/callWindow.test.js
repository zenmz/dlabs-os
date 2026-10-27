// node --test — window mana yang dianggap penjawab panggilan DChat.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { isCallHandlerWindow } from '../callWindow.js';

test('window utama DChat menjawab panggilan', () => {
    assert.ok(isCallHandlerWindow({ pluginSlug: 'dchat', instanceKey: null, args: null }, 'dchat'));
    assert.ok(isCallHandlerWindow({ pluginSlug: 'dchat' }, 'dchat'));
});

test('window share dan peta peer tidak dihitung, jadi panggilan tak hilang saat hanya mereka yang terbuka', () => {
    const share = { pluginSlug: 'dchat', instanceKey: 'share:ab', args: { share: { kind: 'dspec.doc', ref: 'r', nonce: 'ab' } } };
    const peerMap = { pluginSlug: 'dchat', instanceKey: 'peer-map', args: { view: 'peer-map' } };
    assert.equal(isCallHandlerWindow(share, 'dchat'), false);
    assert.equal(isCallHandlerWindow(peerMap, 'dchat'), false);
});

test('window utama yang masih membawa args share tetap penjawab panggilan', () => {
    assert.ok(isCallHandlerWindow({ pluginSlug: 'dchat', instanceKey: null, args: { share: {} } }, 'dchat'));
});

test('paket lain tidak dihitung', () => {
    assert.equal(isCallHandlerWindow({ pluginSlug: 'dspec' }, 'dchat'), false);
    assert.equal(isCallHandlerWindow(null, 'dchat'), false);
});
