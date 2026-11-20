import test from 'node:test';
import assert from 'node:assert/strict';
import { addGroup, loadGroups, removeGroup, saveGroups, addGroupsSink, mergeGroupKey, patchGroup, isAdminMode, canManage, upsertGroupByTopic } from '../groups.js';
import { encodeInvite, parseInvite } from '../invites.js';
import { mergeGroup, mergeGroupLists, enqueue, toWire, readQueue, writeQueue } from '../groupsync.js';

const ME = '1'.repeat(64);
const A = '2'.repeat(64);
const B = '3'.repeat(64);
const T1 = '4'.repeat(64);
const T2 = '5'.repeat(64);
const K0 = 'a'.repeat(64);
const K1 = 'b'.repeat(64);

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

const grp = (over) => ({ id: 'g-x', title: 'Tim', members: [A], topic: T1, keys: [{ hex: K0, epoch: 0 }], keyHex: K0, epoch: 0, ...over });

test('saveGroups tells the sink which groups changed and which were removed', () => {
    resetStorage();
    const calls = [];
    const off = addGroupsSink((_, ev) => calls.push(ev));
    const g = addGroup(ME, { title: 'Tim', members: [A] });
    assert.deepEqual(calls.at(-1), { changed: [g.topic], removed: [] });
    assert.ok(loadGroups(ME)[0].updatedAt > 0, 'a change is timestamped');

    calls.length = 0;
    saveGroups(ME, loadGroups(ME));
    assert.equal(calls.length, 0, 'saving without a change does not call the sink');

    removeGroup(ME, g.id);
    assert.deepEqual(calls.at(-1), { changed: [], removed: [g.topic] });
    off();
});

test('saveGroups silent does not call the sink and stamp:false keeps updatedAt', () => {
    resetStorage();
    const calls = [];
    const off = addGroupsSink((_, ev) => calls.push(ev));
    saveGroups(ME, [grp({ updatedAt: 42 })], { stamp: false, silent: true });
    assert.equal(calls.length, 0);
    assert.equal(loadGroups(ME)[0].updatedAt, 42);
    off();
});

test('a key rotation is recorded as a change', () => {
    resetStorage();
    saveGroups(ME, [grp({})], { silent: true });
    const calls = [];
    const off = addGroupsSink((_, ev) => calls.push(ev));
    mergeGroupKey(ME, { topic: T1, keyHex: K1, epoch: 1 });
    assert.deepEqual(calls.at(-1).changed, [T1]);
    off();
});

test('mergeGroup: keys always merge, name and members follow the newest copy', () => {
    const local = grp({ title: 'Lama', updatedAt: 10 });
    const remote = grp({ title: 'Baru', members: [A, B], keys: [{ hex: K1, epoch: 1 }], keyHex: K1, epoch: 1, updatedAt: 20 });
    const m = mergeGroup(local, remote);
    assert.equal(m.title, 'Baru');
    assert.deepEqual(m.members, [A, B]);
    assert.deepEqual(m.keys.map((k) => k.hex), [K1, K0]);
    assert.equal(m.keyHex, K1);

    const m2 = mergeGroup({ ...local, updatedAt: 30 }, remote);
    assert.equal(m2.title, 'Lama', 'the newer local copy wins');
    assert.equal(m2.keyHex, K1, 'the newest key still comes from the node');
});

test('mergeGroupLists: node-only groups are added, groups the node lags behind on go into push', () => {
    const local = [grp({ topic: T1, updatedAt: 5 })];
    const remote = [grp({ topic: T1, updatedAt: 5 }), grp({ topic: T2, id: 'g-2', updatedAt: 1 })];
    const { merged, push } = mergeGroupLists(local, remote);
    assert.deepEqual(merged.map((g) => g.topic), [T1, T2]);
    assert.deepEqual(push, [], 'identical content is not resent');

    const r2 = mergeGroupLists([grp({ topic: T1, title: 'Ganti', updatedAt: 9 })], [grp({ topic: T1, updatedAt: 5 })]);
    assert.deepEqual(r2.push, [T1]);

    const r3 = mergeGroupLists([grp({ topic: T2 })], []);
    assert.deepEqual(r3.push, [T2], 'a local group missing on the node is uploaded');
});

test('enqueue: a save and a delete of the same topic cancel out', () => {
    let q = { dirty: [], deleted: [] };
    q = enqueue(q, { changed: [T1] });
    q = enqueue(q, { removed: [T1] });
    assert.deepEqual(q, { dirty: [], deleted: [T1] });
    q = enqueue(q, { changed: [T1] });
    assert.deepEqual(q, { dirty: [T1], deleted: [] });
});

test('the queue survives in localStorage', () => {
    resetStorage();
    writeQueue(ME, { dirty: [T1], deleted: [T2] });
    assert.deepEqual(readQueue(ME), { dirty: [T1], deleted: [T2] });
    assert.deepEqual(readQueue(A), { dirty: [], deleted: [] });
});

test('toWire truncates long names and uses the key history', () => {
    const w = toWire(grp({ title: 'x'.repeat(200), keys: undefined, keyHex: K0 }));
    assert.equal(w.title.length, 120);
    assert.deepEqual(w.keys, [{ hex: K0, epoch: 0 }]);
});

test('a new group has its creator as admin from the start', () => {
    resetStorage();
    const g = addGroup(ME, { title: 'Tim', members: [A] });
    assert.deepEqual(g.admins, [ME]);
    assert.equal(isAdminMode(g), true);
    assert.equal(canManage(g, ME), true);
    assert.equal(canManage(g, A), false);
});

test('an old group without admins stays open to all members', () => {
    const lama = grp({});
    assert.equal(isAdminMode(lama), false);
    assert.equal(canManage(lama, A), true);
});

test('patchGroup saves only when something changed', () => {
    resetStorage();
    saveGroups(ME, [grp({ admins: [ME] })], { silent: true });
    const calls = [];
    const off = addGroupsSink((_, ev) => calls.push(ev));
    patchGroup(ME, T1, { members: [A], admins: [ME] });
    assert.equal(calls.length, 0);
    patchGroup(ME, T1, { members: [A, B, ME], inactive: true });
    assert.deepEqual(loadGroups(ME)[0].members, [A, B], 'self is not in the member list');
    assert.equal(loadGroups(ME)[0].inactive, true);
    assert.equal(calls.length, 1);
    off();
});

test('an invite carries the admin list, and a group from an invite stores it', () => {
    resetStorage();
    const inv = parseInvite(encodeInvite({ topic: T1, title: 'Tim', members: [A, ME], keyHex: K0, admins: [A, 'rusak'] }));
    assert.deepEqual(inv.admins, [A]);
    const g = upsertGroupByTopic(ME, { ...inv, members: [A] });
    assert.deepEqual(g.admins, [A]);
    assert.deepEqual(parseInvite(encodeInvite({ topic: T1, title: 'x', members: [], keyHex: K0 })).admins, []);
});

test('admins are sent to the node and compared on merge', () => {
    assert.deepEqual(toWire(grp({ admins: [ME] })).admins, [ME]);
    const r = mergeGroupLists([grp({ admins: [ME, A], updatedAt: 9 })], [grp({ admins: [ME], updatedAt: 5 })]);
    assert.deepEqual(r.push, [T1]);
});
