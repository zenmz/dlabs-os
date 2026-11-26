// Unit test for lib/groups.js: group key history and rotation when a member is removed.

import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import {
    addGroup, loadGroups, groupKeys, currentEpoch,
    removeMemberAndRotate, mergeGroupKey, upsertGroupByTopic,
} from '../groups.js';

const ME = '1'.repeat(64);
const A = '2'.repeat(64);
const B = '3'.repeat(64);
const TOPIC = '4'.repeat(64);
const KEY_LAMA = '5'.repeat(64);
const KEY_BARU = '6'.repeat(64);

// browser-like localStorage + crypto.getRandomValues; the lib is tested as-is
function resetStorage() {
    const bak = new Map();
    globalThis.localStorage = {
        getItem: (k) => (bak.has(k) ? bak.get(k) : null),
        setItem: (k, v) => bak.set(k, String(v)),
        removeItem: (k) => bak.delete(k),
    };
}
globalThis.crypto ||= {};
globalThis.crypto.getRandomValues ||= (arr) => {
    for (let i = 0; i < arr.length; i++) arr[i] = (i * 7 + 13) % 256;
    return arr;
};

test('new group has one key at epoch 0', () => {
    resetStorage();
    const g = addGroup(ME, { title: 'Tim', members: [A, B] });
    assert.equal(groupKeys(g).length, 1);
    assert.equal(currentEpoch(g), 0);
    assert.match(g.keyHex, /^[0-9a-f]{64}$/);
});

test('removing a member rotates the key WITHOUT dropping the old key', () => {
    resetStorage();
    const g = addGroup(ME, { title: 'Tim', members: [A, B] });
    const kunciAwal = g.keyHex;

    const res = removeMemberAndRotate(ME, g.topic, B);
    assert.deepEqual(res.remaining, [A], 'B leaves, A stays');
    assert.equal(res.epoch, 1);
    assert.notEqual(res.keyHex, kunciAwal, 'the key must change');

    const after = loadGroups(ME)[0];
    const keys = groupKeys(after);
    assert.equal(keys.length, 2, 'the old key is kept as history');
    assert.equal(keys[0].hex, res.keyHex, 'newest first');
    assert.equal(keys[1].hex, kunciAwal);
    assert.equal(after.keyHex, res.keyHex, 'keyHex mirrors the newest key');
});

test('rotating without a member keeps everyone and the old key', () => {
    resetStorage();
    const g = addGroup(ME, { title: 'Tim', members: [A, B] });
    const first = g.keyHex;

    const res = removeMemberAndRotate(ME, g.topic);
    assert.deepEqual(res.remaining, [A, B]);
    assert.equal(res.epoch, 1);
    assert.deepEqual(groupKeys(loadGroups(ME)[0]).map((k) => k.hex), [res.keyHex, first]);
});

test('key with higher epoch is accepted; older/equal epoch is rejected', () => {
    resetStorage();
    const g = addGroup(ME, { title: 'Tim', members: [A] });

    assert.ok(mergeGroupKey(ME, { topic: g.topic, keyHex: KEY_BARU, epoch: 1 }));
    assert.equal(loadGroups(ME)[0].keyHex, KEY_BARU);

    assert.equal(mergeGroupKey(ME, { topic: g.topic, keyHex: KEY_LAMA, epoch: 1 }), null, 'same epoch');
    assert.equal(mergeGroupKey(ME, { topic: g.topic, keyHex: KEY_LAMA, epoch: 0 }), null, 'older epoch');
    assert.equal(loadGroups(ME)[0].keyHex, KEY_BARU, 'the active key must not go down');
});

/** Regression: `upsertGroupByTopic` only set the key when the group had none, so any rotation carried by an invite was swallowed. */
test('re-invite carrying a new key is merged, not ignored', () => {
    resetStorage();
    upsertGroupByTopic(ME, { title: 'Tim', members: [A], topic: TOPIC, keyHex: KEY_LAMA });
    upsertGroupByTopic(ME, {
        title: 'Tim', members: [A], topic: TOPIC,
        keyHex: KEY_BARU, keys: [{ hex: KEY_BARU, epoch: 2 }, { hex: KEY_LAMA, epoch: 0 }],
    });

    const g = loadGroups(ME)[0];
    assert.equal(g.keyHex, KEY_BARU, 'the newest key wins');
    assert.equal(currentEpoch(g), 2);
    assert.ok(groupKeys(g).some((k) => k.hex === KEY_LAMA), 'the old key stays stored');
});

test('invite from an old-version peer (keyHex only) is valid as epoch 0', () => {
    resetStorage();
    upsertGroupByTopic(ME, { title: 'Tim', members: [A], topic: TOPIC, keyHex: KEY_LAMA });
    const g = loadGroups(ME)[0];
    assert.equal(currentEpoch(g), 0);
    assert.equal(groupKeys(g)[0].hex, KEY_LAMA);
});

/** The key-history cap here and in the kernel must match; the test reads the Rust constant so neither side can drift alone. */
test('FE key-history cap == kernel MAX_TOPIC_KEYS', () => {
    const fe = readFileSync(new URL('../groups.js', import.meta.url), 'utf8')
        .match(/const MAX_KEYS = (\d+);/);
    const rustPath = existsSync(new URL('../../../../../crates/dlabs-p2p/src/state.rs', import.meta.url))
        ? new URL('../../../../../crates/dlabs-p2p/src/state.rs', import.meta.url)
        : new URL('../../../../../daemons/p2p/src/state.rs', import.meta.url);
    const rust = readFileSync(rustPath, 'utf8')
        .match(/const MAX_TOPIC_KEYS: usize = (\d+);/);
    assert.ok(fe && rust, 'both constants must be found (renamed? update this test)');
    assert.equal(fe[1], rust[1], 'FE and kernel must keep the same number of keys');
});

/** Successive rotations past the cap: the OLDEST keys must be dropped, not random ones. */
test('key history is trimmed from the oldest when over the cap', () => {
    resetStorage();
    const g = addGroup(ME, { title: 'Tim', members: [A] });
    const hex = (n) => String(n).padStart(2, '0').repeat(32).slice(0, 64);
    for (let e = 1; e <= 70; e++) mergeGroupKey(ME, { topic: g.topic, keyHex: hex(e), epoch: e });

    const keys = groupKeys(loadGroups(ME)[0]);
    assert.equal(keys.length, 64, 'must not grow without bound');
    assert.equal(keys[0].epoch, 70, 'the active key is the highest epoch');
    assert.equal(keys.at(-1).epoch, 7, 'what remains is the newest 64 epochs');
});
