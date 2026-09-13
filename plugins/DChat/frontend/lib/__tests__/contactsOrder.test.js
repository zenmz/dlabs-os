// Urutan daftar kontak DChat (stores/contacts.svelte.js).
//
// Diuji sungguhan karena urutannya tak pernah kelihatan salah di kode: daftar dari
// `/contacts` memang datang terurut nama, jadi bug-nya cuma muncul pada dua hal yang
// tak lewat jalur itu — placeholder pesan-masuk yang ditempelkan di ekor, dan jalur
// pencarian daemon yang mengurut by endpoint_id.
//
// Store-nya file runes (.svelte.js), jadi dikompilasi dulu dengan compileModule lalu
// diimpor lewat data: URL — pola sama dengan plugins/DProject/frontend/lib/__tests__/tabsStore.test.js.
// Specifier relatifnya ikut ditukar jadi URL absolut: modul data: tak punya basis untuk
// me-resolve '../lib/format.js'.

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

/** localStorage tak ada di node:test — store memakainya saat boot. */
function localStorage_shim() {
    if (globalThis.localStorage) return;
    const map = new Map();
    globalThis.localStorage = {
        getItem: (k) => (map.has(k) ? map.get(k) : null),
        setItem: (k, v) => map.set(k, String(v)),
        removeItem: (k) => map.delete(k),
    };
}

test('kontak disajikan terurut nama walau sumbernya tidak', async () => {
    const s = store([
        { endpoint_id: ID('c'), nickname: 'citra' },
        { endpoint_id: ID('a'), nickname: 'Ani' },
        { endpoint_id: ID('b'), local_name: 'budi' },
        { endpoint_id: ME, nickname: 'aku' },
    ]);

    await s.boot();

    assert.deepEqual(s.contacts.map((c) => c.name), ['Ani', 'budi', 'citra']);
});
