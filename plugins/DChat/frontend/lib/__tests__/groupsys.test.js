import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { parseSys, sysWireText, sysLabel, applySys, mapLimit, foldMembership } from '../groupsys.js';
import { receiptStatus } from '../thread.js';

const en = JSON.parse(readFileSync(new URL('../../lang/en.json', import.meta.url), 'utf8'));
const t = (key, params = {}) => en[key].replace(/\{(\w+)\}/g, (_, k) => params[k]);

const ME = 'a'.repeat(64);
const ANI = 'b'.repeat(64);
const BUDI = 'c'.repeat(64);
const CICI = 'd'.repeat(64);
const nameOf = (id) => ({ [ANI]: 'Ani', [BUDI]: 'Budi', [CICI]: 'Cici' }[id] || '?');

test('parseSys accepts add/remove with valid ids only', () => {
    assert.deepEqual(parseSys({ sys: { type: 'add', members: [ANI, 'rusak', ANI] } }), { type: 'add', members: [ANI] });
    assert.equal(parseSys({ sys: { type: 'rename', members: [ANI] } }), null);
    assert.equal(parseSys({ sys: { type: 'add', members: ['rusak'] } }), null);
    assert.equal(parseSys({ text: 'halo' }), null);
});

test('wire text stays readable for peers without system messages', () => {
    assert.equal(sysWireText({ type: 'add', members: [ANI, BUDI, CICI] }, nameOf), '➕ menambahkan Ani, Budi dan Cici ke grup');
    assert.equal(sysWireText({ type: 'remove', members: [ANI] }, nameOf), '➖ mengeluarkan Ani dari grup');
});

test('label is written from the reader point of view', () => {
    assert.equal(sysLabel({ type: 'add', members: [ANI] }, ME, ME, nameOf, t), 'You added Ani');
    assert.equal(sysLabel({ type: 'add', members: [ME, CICI] }, BUDI, ME, nameOf, t), 'Budi added you and Cici');
});

test('applySys adds and removes, but never removes the local node', () => {
    assert.deepEqual(applySys([ANI], { type: 'add', members: [BUDI, ME] }, ME).sort(), [ANI, BUDI].sort());
    assert.deepEqual(applySys([ANI, BUDI], { type: 'remove', members: [ANI, ME] }, ME), [BUDI]);
    assert.deepEqual(applySys([ANI, BUDI], { type: 'promote', members: [ANI] }, ME), [ANI, BUDI], 'jenis lain tidak mengubah anggota');
});

test('mapLimit keeps order and caps concurrency', async () => {
    let inFlight = 0;
    let peak = 0;
    const out = await mapLimit([1, 2, 3, 4, 5], 2, async (n) => {
        inFlight++; peak = Math.max(peak, inFlight);
        await new Promise((r) => setTimeout(r, 5));
        inFlight--;
        return n * 10;
    });
    assert.deepEqual(out, [10, 20, 30, 40, 50]);
    assert.equal(peak, 2);
});

test('group message is delivered only when every other member has it', () => {
    const m = { status: 'sent', deliveredBy: new Set([ANI]), readBy: new Set() };
    assert.equal(receiptStatus(m, [ANI, BUDI]), 'sent');
    m.deliveredBy.add(BUDI);
    assert.equal(receiptStatus(m, [ANI, BUDI]), 'delivered');
});

test('a reader counts as having received the message', () => {
    const m = { status: 'sent', deliveredBy: new Set([ANI]), readBy: new Set([BUDI]) };
    assert.equal(receiptStatus(m, [ANI, BUDI]), 'delivered');
    m.readBy.add(ANI);
    assert.equal(receiptStatus(m, [ANI, BUDI]), 'read');
});

test('receipts from a former member do not complete the count', () => {
    const m = { status: 'sent', deliveredBy: new Set([CICI]), readBy: new Set([CICI]) };
    assert.equal(receiptStatus(m, [ANI]), 'sent');
});

test('status never moves backwards and failed stays failed', () => {
    assert.equal(receiptStatus({ status: 'read', readBy: new Set() }, [ANI]), 'read');
    assert.equal(receiptStatus({ status: 'failed', readBy: new Set([ANI]) }, [ANI]), 'failed');
});

test('1:1 keeps the old behaviour: one receipt is enough', () => {
    assert.equal(receiptStatus({ status: 'sent', deliveredBy: new Set([ANI]) }, [ANI]), 'delivered');
});

const ev = (author, ts, sys) => ({ author, ts, sys });

test('parseSys accepts create, promote and demote', () => {
    assert.deepEqual(parseSys({ sys: { type: 'create', members: [ANI, 'rusak'] } }), { type: 'create', members: [ANI] });
    assert.deepEqual(parseSys({ sys: { type: 'create' } }), { type: 'create', members: [] });
    assert.deepEqual(parseSys({ sys: { type: 'promote', members: [ANI] } }), { type: 'promote', members: [ANI] });
    assert.equal(parseSys({ sys: { type: 'demote', members: [] } }), null);
});

test('wire text and label for admin messages', () => {
    assert.equal(sysWireText({ type: 'create', members: [ANI] }, nameOf), '✨ membuat grup');
    assert.equal(sysWireText({ type: 'promote', members: [ANI] }, nameOf), '⭐ menjadikan Ani admin');
    assert.equal(sysLabel({ type: 'promote', members: [ME] }, ANI, ME, nameOf, t), 'Ani made you an admin');
    assert.equal(sysLabel({ type: 'demote', members: [BUDI] }, ME, ME, nameOf, t), 'You revoked admin from Budi');
});

test('foldMembership: a group without create keeps the open rules', () => {
    assert.equal(foldMembership([ev(ANI, 1, { type: 'add', members: [BUDI] })], ME), null);
    assert.equal(foldMembership([], ME), null);
});

test('foldMembership: the creator is the first admin', () => {
    const f = foldMembership([ev(ME, 1, { type: 'create', members: [ANI, BUDI] })], ME);
    assert.deepEqual(f.members, [ME, ANI, BUDI]);
    assert.deepEqual(f.admins, [ME]);
    assert.equal(f.isMember, true);
});

test('foldMembership: changes from a non-admin are ignored', () => {
    const f = foldMembership([
        ev(ME, 1, { type: 'create', members: [ANI, BUDI] }),
        ev(ANI, 2, { type: 'remove', members: [BUDI] }),
        ev(ANI, 3, { type: 'add', members: [CICI] }),
        ev(ANI, 4, { type: 'promote', members: [ANI] }),
    ], ME);
    assert.deepEqual(f.members, [ME, ANI, BUDI]);
    assert.deepEqual(f.admins, [ME]);
});

test('foldMembership: admin adds, removes and promotes', () => {
    const f = foldMembership([
        ev(ME, 1, { type: 'create', members: [ANI] }),
        ev(ME, 2, { type: 'add', members: [BUDI, CICI] }),
        ev(ME, 3, { type: 'promote', members: [ANI] }),
        ev(ANI, 4, { type: 'remove', members: [CICI] }),
    ], BUDI);
    assert.deepEqual(f.members, [ME, ANI, BUDI]);
    assert.deepEqual(f.admins, [ME, ANI]);
});

test('foldMembership: order of arrival does not matter', () => {
    const events = [
        ev(ME, 1, { type: 'create', members: [ANI] }),
        ev(ME, 2, { type: 'add', members: [BUDI] }),
        ev(ME, 3, { type: 'promote', members: [BUDI] }),
        ev(BUDI, 4, { type: 'remove', members: [ANI] }),
    ];
    assert.deepEqual(foldMembership([...events].reverse(), ME), foldMembership(events, ME));
});

test('foldMembership: a removed admin hands over to the longest-standing member', () => {
    const f = foldMembership([
        ev(ANI, 1, { type: 'create', members: [ME, BUDI] }),
        ev(ANI, 2, { type: 'promote', members: [BUDI] }),
        ev(BUDI, 3, { type: 'remove', members: [ANI] }),
        ev(BUDI, 4, { type: 'demote', members: [BUDI] }),
    ], ME);
    assert.deepEqual(f.members, [ME, BUDI]);
    assert.deepEqual(f.admins, [ME], 'tanpa admin tersisa, anggota terlama jadi admin');
});

test('foldMembership: a removed node learns it is no longer a member', () => {
    const f = foldMembership([
        ev(ANI, 1, { type: 'create', members: [ME] }),
        ev(ANI, 2, { type: 'remove', members: [ME] }),
    ], ME);
    assert.equal(f.isMember, false);
    assert.deepEqual(f.members, [ANI]);
});

test('foldMembership: messages before create and from outsiders are ignored', () => {
    const f = foldMembership([
        ev(CICI, 0, { type: 'add', members: [CICI] }),
        ev(ME, 1, { type: 'create', members: [ANI] }),
        ev(ME, 1, { type: 'create', members: [BUDI] }),
        ev(CICI, 2, { type: 'promote', members: [CICI] }),
    ], ME);
    assert.deepEqual(f.members, [ME, ANI]);
    assert.deepEqual(f.admins, [ME]);
});

const IMG = 'data:image/jpeg;base64,AAAA';

test('parseSys accepts leave, rename and avatar, and rejects bad payloads', () => {
    assert.deepEqual(parseSys({ sys: { type: 'leave' } }), { type: 'leave', members: [] });
    assert.deepEqual(parseSys({ sys: { type: 'rename', title: '  Tim Rilis ' } }), { type: 'rename', members: [], title: 'Tim Rilis' });
    assert.equal(parseSys({ sys: { type: 'rename', title: '   ' } }), null);
    assert.deepEqual(parseSys({ sys: { type: 'avatar', image: IMG } }), { type: 'avatar', members: [], image: IMG });
    assert.deepEqual(parseSys({ sys: { type: 'avatar', image: null } }), { type: 'avatar', members: [], image: null });
    assert.equal(parseSys({ sys: { type: 'avatar', image: 'javascript:alert(1)' } }), null);
    assert.equal(parseSys({ sys: { type: 'avatar', image: 'data:image/jpeg;base64,' + 'A'.repeat(70000) } }), null);
});

test('labels for leave, rename and avatar', () => {
    assert.equal(sysLabel({ type: 'leave', members: [] }, ANI, ME, nameOf, t), 'Ani left the group');
    assert.equal(sysLabel({ type: 'rename', members: [], title: 'Tim' }, ME, ME, nameOf, t), 'You renamed the group to "Tim"');
    assert.equal(sysWireText({ type: 'avatar', members: [], image: IMG }, nameOf), '🖼️ mengganti foto grup');
    assert.equal(sysWireText({ type: 'leave', members: [] }, nameOf), '🚪 keluar dari grup');
});

test('foldMembership: any member may leave, rename and change the photo', () => {
    const f = foldMembership([
        ev(ME, 1, { type: 'create', members: [ANI, BUDI] }),
        ev(ANI, 2, { type: 'rename', members: [], title: 'Satu' }),
        ev(BUDI, 3, { type: 'avatar', members: [], image: IMG }),
        ev(ANI, 4, { type: 'leave', members: [] }),
        ev(ANI, 5, { type: 'rename', members: [], title: 'Dari luar' }),
        ev(CICI, 6, { type: 'avatar', members: [], image: null }),
    ], ME);
    assert.deepEqual(f.members, [ME, BUDI]);
    assert.equal(f.title, 'Satu', 'perubahan dari yang sudah keluar diabaikan');
    assert.equal(f.avatar, IMG);
    assert.deepEqual(f.leaves, [{ author: ANI, ts: 4 }]);
});

test('foldMembership: the only admin leaving hands over admin', () => {
    const f = foldMembership([
        ev(ME, 1, { type: 'create', members: [ANI, BUDI] }),
        ev(ME, 2, { type: 'leave', members: [] }),
    ], ANI);
    assert.deepEqual(f.admins, [ANI]);
    assert.equal(foldMembership([ev(ME, 1, { type: 'create', members: [ANI] }), ev(ME, 2, { type: 'leave', members: [] })], ME).isMember, false);
    assert.equal(foldMembership([ev(ME, 1, { type: 'create', members: [] })], ME).avatar, undefined, 'belum pernah diganti');
});
