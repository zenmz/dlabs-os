// lib/instances.js: closing one DChat window unmounts that window's App, not the latest one.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createInstanceMap } from '../instances.js';

function tracked() {
    const unmounted = [];
    return { map: createInstanceMap({ unmount: (i) => unmounted.push(i) }), unmounted };
}

test('take(container) returns the instance mounted there', () => {
    const { map } = tracked();
    const main = {}, share = {};
    map.add(main, 'app-main');
    map.add(share, 'app-share');

    assert.equal(map.take(main), 'app-main');
    assert.equal(map.size, 1);
    assert.equal(map.take(main), undefined);
    assert.equal(map.take(share), 'app-share');
});

test('take() without a container falls back to the latest mount', () => {
    const { map } = tracked();
    map.add({}, 'first');
    map.add({}, 'second');

    assert.equal(map.take(), 'second');
    assert.equal(map.take(), 'first');
    assert.equal(map.take(), undefined);
});

test('mounting into a container that still holds an App unmounts the old one', () => {
    const { map, unmounted } = tracked();
    const el = {};
    map.add(el, 'old');
    map.add(el, 'new');
    assert.deepEqual(unmounted, ['old']);
    assert.equal(map.size, 1);
    assert.equal(map.take(el), 'new');
});

test('release unmounts only that container', () => {
    const { map, unmounted } = tracked();
    const a = {}, b = {};
    map.add(a, 'A');
    map.add(b, 'B');
    map.release(a);
    map.release(a);
    assert.deepEqual(unmounted, ['A']);
    assert.equal(map.take(b), 'B');
});
