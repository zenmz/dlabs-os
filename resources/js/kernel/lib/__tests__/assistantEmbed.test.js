// node --test — ctx.assistant: finding the embed surface and its mount lifecycle.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { ASSISTANT_NO_SCOPE, ASSISTANT_UNAVAILABLE, ASSISTANT_UNLICENSED, createAssistant, findAssistantSurface } from '../assistantEmbed.js';

const EMBED = { id: 'assistant', kind: 'embed', provides: 'assistant', slug: 'chat' };
const SCOPE = { provider: 'p', ref: { uid: 'u' } };

function fakeBundle() {
    const calls = [];
    return {
        calls,
        mountSurface: (id, el, ctx) => calls.push(['mount', id, el, ctx]),
        unmountSurface: (id, el) => calls.push(['unmount', id, el]),
    };
}

test('only an embed surface that provides the assistant counts', () => {
    assert.equal(findAssistantSurface([{ id: 'panel', kind: 'overlay' }, { id: 'x', kind: 'embed', provides: 'other' }]), null);
    assert.equal(findAssistantSurface([{ id: 'panel', kind: 'overlay' }, EMBED]), EMBED);
    assert.equal(findAssistantSurface(null), null);
});

test('without a provider it is unavailable and mount rejects', async () => {
    const assistant = createAssistant({ surfaces: () => [], load: async () => fakeBundle(), buildCtx: () => ({}) });
    assert.equal(assistant.available(), false);
    await assert.rejects(assistant.mount({}, { scope: SCOPE }).ready, { code: ASSISTANT_UNAVAILABLE });
});

test('mount passes the scope through the widget ctx and destroy unmounts that element', async () => {
    const bundle = fakeBundle();
    const el = { id: 'host' };
    const assistant = createAssistant({ surfaces: () => [EMBED], load: async () => bundle, buildCtx: (s, args) => ({ args, slug: s.slug }) });

    assert.equal(assistant.available(), true);
    const handle = assistant.mount(el, { scope: { provider: 'p', ref: { uid: 'u' } } });
    await handle.ready;
    assert.deepEqual(bundle.calls[0], ['mount', 'assistant', el, { args: { scope: { provider: 'p', ref: { uid: 'u' } }, focus: null, onTurnEnd: null }, slug: 'chat' }]);

    handle.destroy();
    handle.destroy();
    assert.deepEqual(bundle.calls.slice(1), [['unmount', 'assistant', el]]);
});

test('destroy before the bundle loads never mounts', async () => {
    const bundle = fakeBundle();
    let release;
    const gate = new Promise((r) => (release = r));
    const assistant = createAssistant({ surfaces: () => [EMBED], load: async () => (await gate, bundle), buildCtx: () => ({}) });

    const handle = assistant.mount({}, { scope: SCOPE });
    handle.destroy();
    release();
    await handle.ready;
    assert.deepEqual(bundle.calls, []);
});

test('a refused license rejects without loading the bundle', async () => {
    let loaded = false;
    const assistant = createAssistant({
        surfaces: () => [EMBED],
        allowed: async () => false,
        load: async () => ((loaded = true), fakeBundle()),
        buildCtx: () => ({}),
    });
    await assert.rejects(assistant.mount({}, { scope: SCOPE }).ready, { code: ASSISTANT_UNLICENSED });
    assert.equal(loaded, false);
});

test('a mount without a scope is refused, so it never takes over the unscoped chats', async () => {
    let loaded = false;
    const assistant = createAssistant({ surfaces: () => [EMBED], load: async () => ((loaded = true), fakeBundle()), buildCtx: () => ({}) });
    await assert.rejects(assistant.mount({}).ready, { code: ASSISTANT_NO_SCOPE });
    await assert.rejects(assistant.mount({}, { scope: { provider: 'p' } }).ready, { code: ASSISTANT_NO_SCOPE });
    assert.equal(loaded, false);
});
