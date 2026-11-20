// node --test: status-switch expiry choices and where a status comes from.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { currentEventEnd, defaultExpiry, expiryChoices, presenceSource, workdayEnd } from '../presence.js';

const prefs = { working_hours: { 2: { start: '09:00', end: '17:00' }, 6: null } };
// Tue 24 Nov 2026 10:00 in Jakarta = 03:00Z
const NOW = Date.parse('2026-11-24T03:00:00Z');
const occ = (start, end, extra = {}) => ({ all_day: false, show_as: 'busy', start, end, ...extra });

test('the running event with the latest end counts; free and all-day do not', () => {
    const list = [
        occ('2026-11-24T02:30:00Z', '2026-11-24T03:30:00Z'),
        occ('2026-11-24T02:45:00Z', '2026-11-24T04:00:00Z'),
        occ('2026-11-24T02:00:00Z', '2026-11-24T06:00:00Z', { show_as: 'free' }),
        { all_day: true, start_date: '2026-11-24', end_date: '2026-11-25', show_as: 'busy' },
    ];
    assert.equal(currentEventEnd(list, NOW), Date.parse('2026-11-24T04:00:00Z'));
    assert.equal(currentEventEnd([], NOW), null);
});

test('work ends at the configured hour in the display zone, only inside working hours', () => {
    assert.equal(workdayEnd(prefs, 'Asia/Jakarta', NOW), Date.parse('2026-11-24T10:00:00Z'));
    assert.equal(workdayEnd(prefs, 'Asia/Jakarta', Date.parse('2026-11-24T12:00:00Z')), null);
    assert.equal(workdayEnd(prefs, 'Asia/Jakarta', Date.parse('2026-11-28T03:00:00Z')), null);
});

test('expiry choices and the default', () => {
    const withEvent = expiryChoices({ nowMs: NOW, tz: 'Asia/Jakarta', prefs, occurrences: [occ('2026-11-24T02:30:00Z', '2026-11-24T03:30:00Z')] });
    assert.deepEqual(withEvent.map((c) => c.key), ['event', '30m', '1h', 'workday', 'changed']);
    assert.equal(defaultExpiry(withEvent).key, 'event');
    assert.equal(withEvent.at(-1).until, null);

    const idle = expiryChoices({ nowMs: Date.parse('2026-11-24T12:00:00Z'), tz: 'Asia/Jakarta', prefs, occurrences: [] });
    assert.deepEqual(idle.map((c) => c.key), ['30m', '1h', 'changed']);
    assert.equal(defaultExpiry(idle).key, '1h');
});

test('status source: lock beats manual beats calendar', () => {
    assert.deepEqual(presenceSource({ presence: 'away', manual: { status: 'busy', until: null }, calendar: null }), { kind: 'locked' });
    assert.deepEqual(presenceSource({ presence: 'away', manual: { status: 'away', until: 'x' }, calendar: null }), { kind: 'manual', until: 'x' });
    assert.deepEqual(presenceSource({ presence: 'busy', manual: null, calendar: { state: 'busy', until: 'y' } }), { kind: 'calendar', until: 'y' });
    assert.equal(presenceSource({ presence: 'online', manual: null, calendar: null }), null);
});
