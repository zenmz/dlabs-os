// node --test — resolusi i18n (format.js). Dites terpisah dari index.js karena
// index.js bergantung svelte/store + import.meta.glob (butuh Vite), sedangkan
// format.js sengaja bebas dependensi — lihat komentar di format.js.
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

test('interpolate: mengganti {name} dengan params', () => {
    assert.equal(interpolate('Hello, {name}!', { name: 'Dhuta' }), 'Hello, Dhuta!');
});

test('interpolate: placeholder tanpa param di-biarkan apa adanya, bukan dihapus', () => {
    assert.equal(interpolate('Hello, {name}!', {}), 'Hello, {name}!');
});

test('interpolate: tanpa params sama sekali → template dikembalikan mentah', () => {
    assert.equal(interpolate('Hello, {name}!'), 'Hello, {name}!');
});

test('pluralKey: tanpa params.count → key polos', () => {
    assert.equal(pluralKey('greeting.hello', undefined), 'greeting.hello');
});

test('pluralKey: count 1 → suffix _one, selain itu _other', () => {
    assert.equal(pluralKey('greeting.hello', { count: 1 }), 'greeting.hello_one');
    assert.equal(pluralKey('greeting.hello', { count: 3 }), 'greeting.hello_other');
    assert.equal(pluralKey('greeting.hello', { count: 0 }), 'greeting.hello_other');
});

test('resolveMessage: locale aktif ditemukan langsung', () => {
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

test('resolveMessage: locale aktif tak punya key → jatuh ke fallback en', () => {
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

test('resolveMessage: tak ada di locale aktif maupun fallback → key mentah (prod)', () => {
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

test('resolveMessage: key tak ditemukan di dev → dibungkus ⟦ns:key⟧', () => {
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

test('resolveMessage: plural memilih _one/_other lewat params.count sebelum key polos', () => {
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

test('resolveMessage: ganti activeLocale menghasilkan terjemahan berbeda untuk key yang sama', () => {
    const en = resolveMessage({ key: 'greeting.hello', ns: 'kernel', params: { name: 'X' }, catalogs, activeLocale: 'en', fallbackLocale: 'en' });
    const id = resolveMessage({ key: 'greeting.hello', ns: 'kernel', params: { name: 'X' }, catalogs, activeLocale: 'id', fallbackLocale: 'en' });
    assert.notEqual(en, id);
});
