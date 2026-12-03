// node --test: i18n resolution (format.js), tested apart from index.js which needs Vite.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { interpolate, pluralKey, resolveMessage } from '../i18n/format.js';

const catalogs = {
    en: {
        kernel: {
            'greeting.hello': 'Hello, {name}!',
            'greeting.hello_one': '{count} greeting',
            'greeting.hello_other': '{count} greetings',
            'only.in.en': 'Only in English',
        },
    },
    id: {
        kernel: {
            'greeting.hello': 'Halo, {name}!',
        },
    },
};

test('interpolate: replaces {name} with params', () => {
    assert.equal(interpolate('Hello, {name}!', { name: 'Dhuta' }), 'Hello, Dhuta!');
});

test('interpolate: placeholder without a param is left as-is, not removed', () => {
    assert.equal(interpolate('Hello, {name}!', {}), 'Hello, {name}!');
});

test('interpolate: no params at all returns the raw template', () => {
    assert.equal(interpolate('Hello, {name}!'), 'Hello, {name}!');
});

test('pluralKey: no params.count returns the plain key', () => {
    assert.equal(pluralKey('greeting.hello', undefined), 'greeting.hello');
});

test('pluralKey: count 1 gets suffix _one, otherwise _other', () => {
    assert.equal(pluralKey('greeting.hello', { count: 1 }), 'greeting.hello_one');
    assert.equal(pluralKey('greeting.hello', { count: 3 }), 'greeting.hello_other');
    assert.equal(pluralKey('greeting.hello', { count: 0 }), 'greeting.hello_other');
});

test('resolveMessage: active locale is found directly', () => {
    const result = resolveMessage({
        key: 'greeting.hello',
        ns: 'kernel',
        params: { name: 'Dhuta' },
        catalogs,
        activeLocale: 'id',
        fallbackLocale: 'en',
    });
    assert.equal(result, 'Halo, Dhuta!');
});

test('resolveMessage: active locale lacks the key and falls back to en', () => {
    const result = resolveMessage({
        key: 'only.in.en',
        ns: 'kernel',
        params: undefined,
        catalogs,
        activeLocale: 'id',
        fallbackLocale: 'en',
    });
    assert.equal(result, 'Only in English');
});

test('resolveMessage: missing in active and fallback locale returns the raw key (prod)', () => {
    const result = resolveMessage({
        key: 'never.registered',
        ns: 'kernel',
        params: undefined,
        catalogs,
        activeLocale: 'id',
        fallbackLocale: 'en',
        dev: false,
    });
    assert.equal(result, 'never.registered');
});

test('resolveMessage: key not found in dev is wrapped as ⟦ns:key⟧', () => {
    const result = resolveMessage({
        key: 'never.registered',
        ns: 'kernel',
        params: undefined,
        catalogs,
        activeLocale: 'id',
        fallbackLocale: 'en',
        dev: true,
    });
    assert.equal(result, '⟦kernel:never.registered⟧');
});

test('resolveMessage: plural picks _one/_other via params.count before the plain key', () => {
    const one = resolveMessage({
        key: 'greeting.hello',
        ns: 'kernel',
        params: { count: 1 },
        catalogs,
        activeLocale: 'en',
        fallbackLocale: 'en',
    });
    const other = resolveMessage({
        key: 'greeting.hello',
        ns: 'kernel',
        params: { count: 5 },
        catalogs,
        activeLocale: 'en',
        fallbackLocale: 'en',
    });
    assert.equal(one, '1 greeting');
    assert.equal(other, '5 greetings');
});

test('resolveMessage: switching activeLocale gives a different translation for the same key', () => {
    const en = resolveMessage({ key: 'greeting.hello', ns: 'kernel', params: { name: 'X' }, catalogs, activeLocale: 'en', fallbackLocale: 'en' });
    const id = resolveMessage({ key: 'greeting.hello', ns: 'kernel', params: { name: 'X' }, catalogs, activeLocale: 'id', fallbackLocale: 'en' });
    assert.notEqual(en, id);
});

test('ensureCatalog: remembers the namespace so a later locale switch can load it', async () => {
    const { ensureCatalog, registerCatalogLoader, requestedNamespaces, hasCatalog } = await import('../i18n/catalogs.js');
    registerCatalogLoader('pkg-test', 'id', async () => ({ default: { 'a.b': 'Halo' } }));
    await ensureCatalog('pkg-test', 'en');
    assert.ok(requestedNamespaces().includes('pkg-test'));
    await ensureCatalog('pkg-test', 'id');
    assert.ok(hasCatalog('pkg-test', 'id'));
});
