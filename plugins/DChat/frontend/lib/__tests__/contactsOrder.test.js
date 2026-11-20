// Contact list order of DChat (stores/contacts.svelte.js).
//
// Order bugs never look wrong in code: `/contacts` arrives name-sorted, so they only show on two paths
// that skip it: the incoming-message placeholder appended at the tail, and the daemon search sorted by endpoint_id.
//
// The store is a runes file (.svelte.js): compiled with compileModule and imported via a data: URL
// (same pattern as DProject tabsStore.test.js); relative specifiers are rewritten to absolute URLs.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { compileModule } from 'svelte/compiler';

const HERE = path.resolve(fileURLToPath(new URL('.', import.meta.url)));
const SRC = path.resolve(HERE, '../../stores/contacts.svelte.js');

const { js } = compileModule(fs.readFileSync(SRC, 'utf8'), { filename: SRC, generate: 'client' });
const code = js.code
    .replace(/'svelte\/internal\/client'/, JSON.stringify(import.meta.resolve('svelte/internal/client')))
    .replace(/'(\.\.?\/[^']+)'/g, (_, rel) =>
        JSON.stringify(pathToFileURL(path.resolve(path.dirname(SRC), rel)).href),
    );
const { createContactsStore } = await import(
    `data:text/javascript;base64,${Buffer.from(code).toString('base64')}`
);

const ME = 'f'.repeat(64);
const ID = (c) => c.repeat(64);

function store(list) {
    localStorage_shim();
    const hub = {
        identity: { myId: ME },
        presence: { ensureKnownPinned() {}, pinContact() {}, unpin() {} },
        conversations: { joinAllKnown() {}, convList: [] },
    };
    return createContactsStore({
        svc: { contacts: { list: async () => list }, topicFor: async () => 'topic' },
        toast: () => {},
        hub,
    });
}

/** node:test has no localStorage; the store uses it at boot. */
function localStorage_shim() {
    if (globalThis.localStorage) return;
    const map = new Map();
    globalThis.localStorage = {
        getItem: (k) => (map.has(k) ? map.get(k) : null),
        setItem: (k, v) => map.set(k, String(v)),
        removeItem: (k) => map.delete(k),
    };
}

test('contacts are listed name-sorted even when the source is not', async () => {
    const s = store([
        { endpoint_id: ID('c'), nickname: 'citra' },
        { endpoint_id: ID('a'), nickname: 'Ani' },
        { endpoint_id: ID('b'), local_name: 'budi' },
        { endpoint_id: ME, nickname: 'aku' },
    ]);

    await s.boot();

    assert.deepEqual(s.contacts.map((c) => c.name), ['Ani', 'budi', 'citra']);
});
