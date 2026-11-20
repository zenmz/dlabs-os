// node --test: the Today card's reminder loop holds non-focus reminders during focus and claims once focus ends.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { holdsReminder, startReminderLoop } from '../../../../../widgets/DCalendar/frontend/lib/reminderLoop.js';

globalThis.window ??= { addEventListener() {}, removeEventListener() {} };

const due = (showAs) => ({ event_id: 1, occurrence_start: '2026-11-24T07:00:00Z', offset_minutes: 10, due_at: new Date(Date.now() - 1000).toISOString(), show_as: showAs });

test('focus holds other reminders but not the focus event itself', () => {
    assert.equal(holdsReminder({ presence: 'focus' }, due('busy')), true);
    assert.equal(holdsReminder({ presence: 'focus' }, due('focus')), false);
    assert.equal(holdsReminder({ presence: 'busy' }, due('busy')), false);
    assert.equal(holdsReminder(null, due('busy')), false);
});

async function run(hold) {
    const calls = [];
    const notified = [];
    const request = async (path) => {
        calls.push(path);
        if (path.startsWith('/reminders/upcoming')) return { reminders: [due('busy')], server_now: new Date().toISOString() };
        if (path === '/reminders/missed') return { reminders: [] };
        if (path === '/reminders/claim') return { claimed: true, server_now: new Date().toISOString() };
        return {};
    };
    const stop = startReminderLoop({ request, notify: (r) => notified.push(r), onMissed: async () => {}, shouldHold: () => hold, isHolding: () => hold });
    await new Promise((r) => setTimeout(r, 50));
    stop();
    return { calls, notified };
}

test('a held reminder is not claimed and the missed check waits', async () => {
    const { calls, notified } = await run(true);
    assert.equal(calls.includes('/reminders/claim'), false);
    assert.equal(calls.includes('/reminders/missed'), false);
    assert.equal(notified.length, 0);
});

test('without a hold the due reminder is claimed and shown once', async () => {
    const { calls, notified } = await run(false);
    assert.equal(calls.filter((c) => c === '/reminders/claim').length, 1);
    assert.equal(notified.length, 1);
});
