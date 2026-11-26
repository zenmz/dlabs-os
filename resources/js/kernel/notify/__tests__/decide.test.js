// Runner: `node --test`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { decide, dndActive } from '../decide.js';

const at = (hm) => new Date(`2026-11-25T${hm}:00`);
const base = { prefs: { toast: true, os: true, sound: true, dnd: { manual: false }, packages: {} }, focused: true, osAllowed: true, now: at('12:00') };
const n = { source: 'dchat', kind: 'message', priority: 'normal' };

test('focused page shows a toast with sound', () => {
    assert.deepEqual(decide(n, base), { toast: true, os: false, sound: true });
});

test('unfocused page uses the OS notification, or a toast without permission', () => {
    assert.deepEqual(decide(n, { ...base, focused: false }), { toast: false, os: true, sound: true });
    assert.deepEqual(decide(n, { ...base, focused: false, osAllowed: false }), { toast: true, os: false, sound: true });
});

test('package and kind switches and package filters', () => {
    assert.deepEqual(decide(n, { ...base, prefs: { ...base.prefs, packages: { dchat: { enabled: false } } } }), { toast: false, os: false, sound: false });
    assert.deepEqual(decide(n, { ...base, prefs: { ...base.prefs, packages: { dchat: { kinds: { message: false } } } } }), { toast: false, os: false, sound: false });
    assert.deepEqual(decide(n, { ...base, prefs: { ...base.prefs, packages: { dchat: { sound: false } } } }), { toast: true, os: false, sound: false });
    assert.deepEqual(decide(n, { ...base, filter: 'silent' }), { toast: false, os: false, sound: false });
    assert.deepEqual(decide(n, { ...base, filter: 'unknown' }), { toast: true, os: false, sound: true });
    assert.deepEqual(decide(n, { ...base, filter: 'mute' }), { toast: true, os: false, sound: false });
});

test('present hints', () => {
    assert.deepEqual(decide({ ...n, meta: { present: 'sound' } }, base), { toast: false, os: false, sound: true });
    assert.deepEqual(decide({ ...n, meta: { present: 'silent' } }, base), { toast: false, os: false, sound: false });
});

test('do not disturb holds everything except allowed high priority', () => {
    const dnd = { ...base, prefs: { ...base.prefs, dnd: { manual: true, allow_high: true } } };
    assert.deepEqual(decide(n, dnd), { toast: false, os: false, sound: false });
    assert.deepEqual(decide({ ...n, priority: 'high' }, dnd), { toast: true, os: false, sound: true });
    const strict = { ...base, prefs: { ...base.prefs, dnd: { manual: true, allow_high: false } } };
    assert.deepEqual(decide({ ...n, priority: 'high' }, strict), { toast: false, os: false, sound: false });
});

test('dnd: manual, until, and a schedule crossing midnight', () => {
    const night = { schedule: { enabled: true, from: '22:00', to: '07:00' } };
    assert.equal(dndActive(night, at('23:30')), true);
    assert.equal(dndActive(night, at('06:59')), true);
    assert.equal(dndActive(night, at('07:00')), false);
    assert.equal(dndActive(night, at('12:00')), false);
    assert.equal(dndActive({ schedule: { enabled: true, from: '13:00', to: '14:00' } }, at('13:30')), true);
    assert.equal(dndActive({ schedule: { enabled: false, from: '00:00', to: '23:59' } }, at('12:00')), false);
    assert.equal(dndActive({ manual: true, schedule: { enabled: true, from: '22:00', to: '07:00' } }, at('12:00')), true);
    assert.equal(dndActive({ until: '2026-11-25T13:00:00' }, at('12:00')), true);
    assert.equal(dndActive({ until: '2026-11-25T11:00:00' }, at('12:00')), false);
    assert.equal(dndActive(null, at('12:00')), false);
});
