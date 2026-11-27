import { test } from 'node:test';
import assert from 'node:assert/strict';

const writes = [];
globalThis.fetch = async (url, options = {}) => {
    if (options.method === 'PUT') writes.push(JSON.parse(options.body).items);

    return { ok: true, json: async () => ({ items: [] }) };
};

const { desktopIcons, selectedIcons, removeIcons } = await import('../desktopIconStore.js');

const icons = [
    { slug: 'dchat', col: 0, row: 0 },
    { slug: 'dnote', col: 1, row: 0 },
    { slug: 'dcode', col: 2, row: 0 },
];

test('removeIcons: one save for every id, unknown ids untouched, selection follows', () => {
    desktopIcons.set([...icons]);
    selectedIcons.set(new Set(['dchat', 'dcode']));
    writes.length = 0;

    removeIcons(['dchat', 'dcode', 'not-a-shortcut']);

    assert.equal(writes.length, 1, 'a multi-selection write must not save once per icon');
    assert.deepEqual(
        writes[0].map((i) => i.slug),
        ['dnote'],
    );
    assert.deepEqual([...selectedIconsValue()], []);
});

function selectedIconsValue() {
    let value = null;
    selectedIcons.subscribe((s) => (value = s))();

    return value;
}
