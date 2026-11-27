// node --test — back/forward stack for PageHeader.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { get } from 'svelte/store';

import { createNavHistory } from '../navHistory.js';

test('starts at the initial entry with nothing to go back or forward to', () => {
    const nav = createNavHistory('widget');
    assert.deepEqual(get(nav), { current: 'widget', canBack: false, canForward: false });
});

test('push, back and forward walk the stack', () => {
    const nav = createNavHistory('a');
    nav.push('b');
    nav.push('c');
    assert.deepEqual(get(nav), { current: 'c', canBack: true, canForward: false });
    nav.back();
    nav.back();
    assert.deepEqual(get(nav), { current: 'a', canBack: false, canForward: true });
    nav.back();
    assert.equal(get(nav).current, 'a');
    nav.forward();
    assert.equal(get(nav).current, 'b');
});

test('push after going back drops the forward entries', () => {
    const nav = createNavHistory('a');
    nav.push('b');
    nav.push('c');
    nav.back();
    nav.push('d');
    assert.deepEqual(get(nav), { current: 'd', canBack: true, canForward: false });
    nav.back();
    assert.equal(get(nav).current, 'b');
});

test('pushing the current entry again is ignored, objects compare shallowly', () => {
    const product = { id: 1 };
    const nav = createNavHistory({ view: 'discover' });
    nav.push({ view: 'discover' });
    assert.equal(get(nav).canBack, false);
    nav.push({ view: 'product', product });
    nav.push({ view: 'product', product });
    nav.back();
    assert.deepEqual(get(nav).current, { view: 'discover' });
});

test('replace swaps the current entry without adding history', () => {
    const nav = createNavHistory('a');
    nav.push('b');
    nav.replace('c');
    assert.deepEqual(get(nav), { current: 'c', canBack: true, canForward: false });
    nav.back();
    assert.equal(get(nav).current, 'a');
});

test('the stack is capped at the limit', () => {
    const nav = createNavHistory(0, { limit: 3 });
    for (let i = 1; i <= 5; i++) nav.push(i);
    nav.back();
    nav.back();
    assert.deepEqual(get(nav), { current: 3, canBack: false, canForward: true });
});
