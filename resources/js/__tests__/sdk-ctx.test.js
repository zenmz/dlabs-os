// Runner: `node --test`. The transport-independent half of the SDK ctx (capabilities, api, storage, scoped p2p).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { grantsFor, isKnownCapability, SdkCapabilityError } from '../kernel/sdk/capabilities.js';
import { createApi, createNotify, createSettings, createStorage, createWindows, scopeP2p, ApiError } from '../kernel/sdk/members.js';

const fakeP2p = () => {
    const calls = [];
    const rec = (name) => (...args) => { calls.push([name, ...args]); return { name, args }; };
    return {
        calls,
        status: { subscribe() {} },
        connectedPeers: { subscribe() {} },
        pinnedLinks: { subscribe() {} },
        ready: rec('ready'), identity: rec('identity'), iceServers: rec('iceServers'),
        mailbox: rec('mailbox'), feed: rec('feed'), doc: rec('doc'), topic: rec('topic'), listDocs: rec('listDocs'),
        sendFile: rec('sendFile'), fileUrl: rec('fileUrl'), pullFile: rec('pullFile'), signal: rec('signal'), on: rec('on'),
        contacts: { list: rec('contacts.list'), search: rec('contacts.search'), add: rec('contacts.add') },
        pins: {}, trust: {}, config: {}, lan: {}, presence: {},
    };
};

test('a manifest without "sdk" is legacy and grants everything', () => {
    const g = grantsFor({ slug: 'x' });
    assert.equal(g.legacy, true);
    assert.equal(g.has('p2p.admin'), true);
});

test('a manifest with "sdk" grants only known declared capabilities', () => {
    const g = grantsFor({ sdk: '^1.0', permissions: ['p2p.docs', 'p2p.mailbox:dmarket', 'made.up'] });
    assert.equal(g.legacy, false);
    assert.deepEqual([...g.capabilities], ['p2p.docs', 'p2p.mailbox:dmarket']);
    assert.equal(g.has('p2p.files'), false);
});

test('labelled capabilities need a valid label', () => {
    assert.equal(isKnownCapability('p2p.mailbox:dchat'), true);
    assert.equal(isKnownCapability('p2p.mailbox'), false);
    assert.equal(isKnownCapability('p2p.mailbox:Bad Label'), false);
    assert.equal(isKnownCapability('background'), true);
});

test('scoped p2p binds mailbox and feed to the own slug', () => {
    const p2p = fakeP2p();
    const scoped = scopeP2p(p2p, 'dproject', grantsFor({ sdk: '^1.0', permissions: [] }));
    scoped.mailbox();
    scoped.mailbox('dproject');
    assert.deepEqual(p2p.calls.map((c) => c.slice(0, 2)), [['mailbox', 'dproject'], ['mailbox', 'dproject']]);
    assert.throws(() => scoped.mailbox('dchat'), SdkCapabilityError);
    assert.throws(() => scoped.feed('dchat'), SdkCapabilityError);
});

test('scoped p2p allows a foreign label only when declared', () => {
    const p2p = fakeP2p();
    const scoped = scopeP2p(p2p, 'dmarket-goods', grantsFor({ sdk: '^1.0', permissions: ['p2p.mailbox:dmarket'] }));
    scoped.mailbox('dmarket');
    assert.deepEqual(p2p.calls[0].slice(0, 2), ['mailbox', 'dmarket']);
});

test('scoped p2p leaves ungranted members off', () => {
    const scoped = scopeP2p(fakeP2p(), 'a', grantsFor({ sdk: '^1.0', permissions: ['p2p.contacts'] }));
    for (const member of ['doc', 'topic', 'sendFile', 'signal', 'on', 'pins', 'trust', 'config', 'lan', 'presence', 'pinnedLinks']) {
        assert.equal(scoped[member], undefined, member);
    }
    assert.deepEqual(Object.keys(scoped.contacts).sort(), ['list', 'search']);
    assert.ok(Object.isFrozen(scoped.contacts));
    assert.ok(Object.isFrozen(scoped));
});

test('scoped p2p exposes granted groups', () => {
    const scoped = scopeP2p(fakeP2p(), 'a', grantsFor({ sdk: '^1.0', permissions: ['p2p.docs', 'p2p.files', 'p2p.events', 'p2p.contacts.write'] }));
    for (const member of ['doc', 'topic', 'listDocs', 'sendFile', 'fileUrl', 'pullFile', 'on']) assert.equal(typeof scoped[member], 'function', member);
    assert.equal(typeof scoped.contacts.add, 'function');
    assert.ok(Object.isFrozen(scoped.contacts));
    scoped.contacts.add('peer');
});

test('scoped admin objects cannot patch the kernel originals', () => {
    const p2p = fakeP2p();
    p2p.pins = { list() { return 'kernel'; } };
    const scoped = scopeP2p(p2p, 'a', grantsFor({ sdk: '^1.0', permissions: ['p2p.admin'] }));
    assert.throws(() => { 'use strict'; scoped.pins.list = () => 'patched'; }, TypeError);
    assert.equal(p2p.pins.list(), 'kernel');
    assert.equal(scoped.pins.list(), 'kernel');
});

test('ctx.api sends the package and request markers and resolves relative paths against apiBase', async () => {
    const seen = [];
    const api = createApi('dnotify', '/api/plugins/dnotify', {
        fetch: async (url, init) => { seen.push({ url, init }); return new Response(JSON.stringify({ ok: true }), { status: 200 }); },
    });
    assert.deepEqual(await api.json('items', { method: 'POST', body: { a: 1 } }), { ok: true });
    assert.equal(seen[0].url, '/api/plugins/dnotify/items');
    assert.equal(seen[0].init.headers.get('X-DLabsOS-Package'), 'dnotify');
    assert.equal(seen[0].init.headers.get('X-DLabsOS-Request'), '1');
    assert.equal(seen[0].init.headers.get('Content-Type'), 'application/json');
    assert.equal(seen[0].init.body, '{"a":1}');

    await api.sdk('/notifications');
    assert.equal(seen[1].url, '/api/sdk/v1/notifications');
});

test('ctx.api throws ApiError with the server key', async () => {
    const api = createApi('a', '/api/plugins/a', {
        fetch: async () => new Response(JSON.stringify({ key: 'sdk.capability_missing', params: { capability: 'x' } }), { status: 403 }),
        translate: (b) => `t:${b.key}`,
    });
    await assert.rejects(api.json('x'), (e) => e instanceof ApiError && e.status === 403 && e.key === 'sdk.capability_missing' && e.message === 't:sdk.capability_missing');
});

test('ctx.api rejects a relative path without apiBase', async () => {
    const api = createApi('a', null, { fetch: async () => new Response('{}') });
    await assert.rejects(api.fetch('x'), /apiBase/);
});

test('ctx.api never leaves the page origin', async () => {
    const seen = [];
    const api = createApi('a', '/api/a', { origin: 'http://127.0.0.1:8765', fetch: async (url) => { seen.push(url); return new Response('{}'); } });
    await assert.rejects(api.json('//evil.test/x'), /origin/);
    await assert.rejects(api.json('/\\evil.test/x'), /origin/);
    await assert.rejects(api.json('/\t/evil.test/x'), /origin/);
    await api.json('https://evil.test/x');
    assert.deepEqual(seen, ['/api/a/https://evil.test/x']);
});

test('ctx.api keeps same-origin paths, query and colons intact', async () => {
    const seen = [];
    const api = createApi('a', '/api/a', { origin: 'http://127.0.0.1:8765', fetch: async (url) => { seen.push(url); return new Response('{}'); } });
    await api.json('tasks:batch');
    await api.json('/api/x?u=http://other.test/y');
    assert.deepEqual(seen, ['/api/a/tasks:batch', '/api/x?u=http://other.test/y']);
});

test('ctx.api keeps caller headers in every form and passes non-plain bodies through', async () => {
    const seen = [];
    const api = createApi('a', '/api/a', { fetch: async (url, init) => { seen.push(init); return new Response('{}'); } });
    await api.json('x', { method: 'POST', body: { a: 1 }, headers: new Headers({ 'X-Idempotency': 'k' }) });
    await api.json('x', { method: 'POST', body: [1], headers: [['X-Foo', '1']] });
    await api.json('x', { method: 'POST', body: { a: 1 }, headers: { 'content-type': 'application/merge-patch+json' } });
    const form = new URLSearchParams({ q: '1' });
    await api.json('x', { method: 'POST', body: form });
    const bytes = new Uint8Array([1, 2]);
    await api.json('x', { method: 'POST', body: bytes });

    assert.equal(seen[0].headers.get('X-Idempotency'), 'k');
    assert.equal(seen[0].headers.get('Content-Type'), 'application/json');
    assert.equal(seen[1].headers.get('X-Foo'), '1');
    assert.equal(seen[1].body, '[1]');
    assert.equal(seen[2].headers.get('Content-Type'), 'application/merge-patch+json');
    assert.equal(seen[3].body, form);
    assert.equal(seen[4].body, bytes);
    assert.equal(seen[4].headers.has('Content-Type'), false);
});

test('scoped p2p stores are read-only', () => {
    const p2p = fakeP2p();
    p2p.status = { subscribe: () => 'sub', set() {} };
    const scoped = scopeP2p(p2p, 'a', grantsFor({ sdk: '^1.0', permissions: ['p2p.admin'] }));
    assert.equal(scoped.status.set, undefined);
    assert.equal(scoped.pinnedLinks.set, undefined);
    assert.equal(scoped.status.subscribe(() => {}), 'sub');
});

test('ctx.storage namespaces keys per package', () => {
    const map = new Map();
    const fake = { getItem: (k) => (map.has(k) ? map.get(k) : null), setItem: (k, v) => map.set(k, v), removeItem: (k) => map.delete(k), get length() { return map.size; }, key: (i) => [...map.keys()][i] };
    const a = createStorage('a', () => fake);
    const b = createStorage('b', () => fake);
    a.set('k', { v: 1 });
    b.set('k', 2);
    assert.deepEqual(a.get('k'), { v: 1 });
    assert.equal(b.get('k'), 2);
    assert.deepEqual(a.keys(), ['k']);
    a.remove('k');
    assert.equal(a.get('k', 'none'), 'none');
    assert.ok(map.has('dlabsos:b:k'));
});

test('ctx.settings round-trips through the SDK settings endpoint', async () => {
    const seen = [];
    const store = new Map();
    const api = createApi('a', '/api/a', {
        origin: 'http://127.0.0.1',
        fetch: async (url, init) => {
            seen.push([init.method ?? 'GET', url, init.headers.get('X-DLabsOS-Package')]);
            const key = decodeURIComponent(url.split('/').pop());
            if (init.method === 'PUT') store.set(key, JSON.parse(init.body).value);
            if (init.method === 'DELETE') store.delete(key);
            return new Response(JSON.stringify({ key, value: store.get(key) ?? null }));
        },
    });
    const settings = createSettings(api);

    assert.equal(await settings.get('mode', 'light'), 'light');
    assert.deepEqual(await settings.set('mode', { dark: true }), { dark: true });
    assert.deepEqual(await settings.get('mode'), { dark: true });
    await settings.remove('mode');
    assert.equal(await settings.get('mode', 'light'), 'light');
    assert.deepEqual(seen[1], ['PUT', '/api/sdk/v1/settings/mode', 'a']);
});

function fakeHost() {
    const calls = [];
    const rec = (name, ret) => (...args) => { calls.push([name, ...args]); return ret; };
    return {
        calls,
        unread: { subscribe: (cb) => { cb(3); return () => {}; }, set() {} },
        pull: rec('pull'), nudge: rec('nudge'), refreshUnread: rec('refreshUnread'), changed: rec('changed', Promise.resolve()),
        markRead: rec('markRead', Promise.resolve()), presentLocal: rec('presentLocal', true),
        addFilter: rec('addFilter', () => {}), onNotificationsChange: rec('onChange', () => {}),
        setPrefs: rec('setPrefs'), permission: rec('permission', 'granted'), requestPermission: rec('requestPermission', Promise.resolve('granted')),
    };
}

function recordingApi(answer = { id: 'x', created: true }) {
    const seen = [];
    const api = createApi('dchat', '/api/plugins/dchat', {
        origin: 'http://127.0.0.1',
        fetch: async (url, init) => { seen.push({ url, method: init.method ?? 'GET', body: init.body ? JSON.parse(init.body) : null }); return new Response(JSON.stringify(answer)); },
    });
    return { api, seen };
}

test('ctx.notify.send posts to the SDK, carries the present hint in meta, and wakes the host', async () => {
    const { api, seen } = recordingApi();
    const host = fakeHost();
    const notify = createNotify(api, 'dchat', grantsFor({ sdk: '^1.1', permissions: [] }), host);

    assert.deepEqual(await notify.send({ kind: 'message', title: 'Ana', present: 'sound' }), { id: 'x', created: true });
    assert.equal(seen[0].url, '/api/sdk/v1/notifications');
    assert.deepEqual(seen[0].body, { kind: 'message', title: 'Ana', meta: { present: 'sound' } });
    assert.ok(host.calls.some(([name]) => name === 'nudge'));
    assert.equal(notify.center, undefined);

    await notify.resolve({ group_key: 'topic-a' });
    assert.deepEqual(seen.at(-1).body, { group_key: 'topic-a' });
});

test('transient notifications skip the server and present locally under the own source', async () => {
    const { api, seen } = recordingApi();
    const host = fakeHost();
    const notify = createNotify(api, 'dchat', grantsFor({ sdk: '^1.1', permissions: [] }), host);

    const result = await notify.send({ transient: true, kind: 'call', title: 'Call', source: 'spoofed' });
    assert.equal(seen.length, 0);
    assert.equal(result.presented, true);
    const [, n] = host.calls.find(([name]) => name === 'presentLocal');
    assert.equal(n.source, 'dchat');
    assert.equal(n.id, null);
});

test('the notification center exists only with notifications.manage', async () => {
    const { api, seen } = recordingApi({ items: [] });
    const host = fakeHost();
    const notify = createNotify(api, 'dnotify', grantsFor({ sdk: '^1.1', permissions: ['notifications.manage'] }), host);

    let unread;
    notify.center.unread.subscribe((v) => { unread = v; });
    assert.equal(unread, 3);
    assert.equal(notify.center.unread.set, undefined);
    await notify.center.list({ unread: true, source: '', limit: 5 });
    assert.equal(seen[0].url, '/api/sdk/v1/notifications?unread=1&limit=5');
    await notify.center.remove('all');
    assert.deepEqual(seen[1].body, { all: true });
    assert.ok(host.calls.some(([name]) => name === 'changed'));
});

test('ctx.windows exposes read-only stores', () => {
    const list = { subscribe: (cb) => { cb([{ id: 'w1' }]); return () => {}; }, set() {} };
    const windows = createWindows({ list, focused: () => ({ subscribe: (cb) => { cb(true); return () => {}; }, set() {} }) });
    assert.equal(windows.list.set, undefined);
    let focused;
    windows.focused('w1').subscribe((v) => { focused = v; });
    assert.equal(focused, true);
    assert.equal(windows.focused('w1').set, undefined);
});
