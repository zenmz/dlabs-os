// node --test: DCalendar date math and occurrence layout.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { addDays, fromZoned, localeWeekStart, startOfWeek, zoned } from '../time.js';
import { queryRange, step, toMonth, toScheduler, visibleDates } from '../layout.js';

test('zoned/fromZoned round-trip, including a DST day', () => {
    assert.deepEqual(zoned('2026-11-24T03:00:00Z', 'Asia/Jakarta'), { date: '2026-11-24', hour: 10, time: '10:00' });
    assert.equal(fromZoned('2026-11-24', 10, 'Asia/Jakarta'), '2026-11-24T03:00:00Z');
    assert.equal(fromZoned('2026-10-25', 9, 'Europe/Amsterdam'), '2026-10-25T08:00:00Z');
    assert.equal(fromZoned('2026-10-24', 9, 'Europe/Amsterdam'), '2026-10-24T07:00:00Z');
});

test('week start and day stepping', () => {
    assert.equal(startOfWeek('2026-11-20', 1), '2026-11-16');
    assert.equal(startOfWeek('2026-11-20', 0), '2026-11-15');
    assert.equal(addDays('2026-12-31', 1), '2027-01-01');
    assert.equal(step('month', '2026-11-20', 1), '2026-12-01');
    assert.equal(step('week', '2026-11-20', -1), '2026-11-13');
    assert.ok([0, 1, 6].includes(localeWeekStart('en-US')));
});

test('visible dates per view and a padded query range', () => {
    assert.deepEqual(visibleDates('day', '2026-11-20', 1), ['2026-11-20']);
    const week = visibleDates('week', '2026-11-20', 1);
    assert.equal(week[0], '2026-11-16');
    assert.equal(week.length, 7);
    const month = visibleDates('month', '2026-11-20', 1);
    assert.equal(month.length, 42);
    assert.equal(month[0], '2026-10-26');
    assert.deepEqual(queryRange(week), { from: '2026-11-15T00:00:00Z', to: '2026-11-24T00:00:00Z' });
});

const timed = (start, end, extra = {}) => ({ all_day: false, start, end, title: 'T', show_as: 'busy', ...extra });

test('timed events land on the display-zone date and hours', () => {
    const { events } = toScheduler([timed('2026-11-24T03:00:00Z', '2026-11-24T03:30:00Z')], visibleDates('week', '2026-11-24', 1), 'Asia/Jakarta');
    assert.equal(events.length, 1);
    assert.equal(events[0].date, '2026-11-24');
    assert.equal(events[0].start, 10);
    assert.equal(events[0].end, 10.5);
    assert.equal(events[0].readonly, false);
});

test('an overnight event splits into readonly segments; one ending at midnight does not', () => {
    const dates = visibleDates('week', '2026-11-24', 1);
    const night = toScheduler([timed('2026-11-24T15:00:00Z', '2026-11-25T01:00:00Z')], dates, 'Asia/Jakarta').events;
    assert.deepEqual(night.map((e) => [e.date, e.start, e.end, e.readonly]), [['2026-11-24', 22, 24, true], ['2026-11-25', 0, 8, true]]);
    const toMidnight = toScheduler([timed('2026-11-24T15:00:00Z', '2026-11-24T17:00:00Z')], dates, 'Asia/Jakarta').events;
    assert.deepEqual(toMidnight.map((e) => [e.date, e.start, e.end, e.readonly]), [['2026-11-24', 22, 24, false]]);
});

test('all-day events clip to the visible dates', () => {
    const dates = visibleDates('week', '2026-11-24', 1);
    const { allDayEvents } = toScheduler([{ all_day: true, start_date: '2026-11-20', end_date: '2026-11-25', title: 'Trip', show_as: 'busy' }], dates, 'UTC');
    assert.deepEqual(allDayEvents.map((e) => [e.date, e.span]), [['2026-11-23', 2]]);
});

test('month chips: timed on the start date with a time, all-day on each date', () => {
    const dates = visibleDates('month', '2026-11-20', 1);
    const chips = toMonth([
        timed('2026-11-24T03:00:00Z', '2026-11-24T04:00:00Z', { title: 'Review' }),
        { all_day: true, start_date: '2026-11-20', end_date: '2026-11-22', title: 'Trip', show_as: 'busy' },
    ], dates, 'Asia/Jakarta', 'en-GB');
    assert.deepEqual(chips.map((c) => [c.date, c.label]), [['2026-11-20', 'Trip'], ['2026-11-21', 'Trip'], ['2026-11-24', '10:00 Review']]);
    const us = toMonth([timed('2026-11-24T06:30:00Z', '2026-11-24T07:00:00Z', { title: 'Demo' })], dates, 'Asia/Jakarta', 'en-US');
    assert.match(us[0].label, /^01:30\sPM Demo$/);
});

test('source items become read-only occurrences that open their package', async () => {
    const { openTarget, toOccurrence } = await import('../sources.js');
    const due = toOccurrence('dproject.task_due', { ref: 'task:1', title: 'Spec', all_day: true, due_date: '2026-11-24', status: 'done', open_intent: { slug: 'dproject', args: { projectUid: 'p', taskUid: 't' } } });
    assert.deepEqual([due.all_day, due.start_date, due.end_date, due.title, due.show_as], [true, '2026-11-24', '2026-11-25', '✓ Spec', 'free']);
    assert.deepEqual(openTarget(due), { pluginSlug: 'dproject', args: { projectUid: 'p', taskUid: 't' } });

    const ranged = toOccurrence('dcode.schedule', { ref: 's:1', title: 'Build', all_day: false, starts_at: '2026-11-24T02:00:00Z', ends_at: '2026-11-24T05:00:00Z', open_intent: { plugin: 'dcode', args: { tab: 'schedule' } } });
    assert.deepEqual([ranged.all_day, ranged.start, ranged.end], [false, '2026-11-24T02:00:00Z', '2026-11-24T05:00:00Z']);
    assert.deepEqual(openTarget(ranged), { pluginSlug: 'dcode', args: { tab: 'schedule' } });

    const span = toOccurrence('dcode.schedule', { ref: 's:2', title: 'Sprint', all_day: true, starts_at: '2026-11-23', ends_at: '2026-11-27', open_intent: {} });
    assert.deepEqual([span.start_date, span.end_date], ['2026-11-23', '2026-11-28']);
});

test('core task deadlines map to the core.tasks target, not a plugin', async () => {
    const { openTarget, toOccurrence, CORE_TASKS } = await import('../sources.js');
    const task = toOccurrence('core.tasks', { ref: 'workspace-task:7', title: 'Pay rent', all_day: true, due_date: '2026-11-24', status: 'todo', open_intent: { slug: 'core.tasks', args: { task: 7 } } });
    assert.deepEqual(openTarget(task), { pluginSlug: CORE_TASKS, args: { task: 7 } });
});

test('openTarget takes only wrapped args; anything else opens the package with no args', async () => {
    const { openTarget, toOccurrence } = await import('../sources.js');
    const wrapped = toOccurrence('x.y', { ref: 'r', title: 't', all_day: true, due_date: '2026-11-24', open_intent: { plugin: 'dcode', args: { a: 1 } } });
    const bare = toOccurrence('dproject.task_due', { ref: 'r', title: 't', all_day: true, due_date: '2026-11-24', open_intent: { slug: 'dproject', projectUid: 'p' } });
    const empty = toOccurrence('dcode.schedule', { ref: 'r', title: 't', all_day: true, due_date: '2026-11-24', open_intent: {} });
    assert.deepEqual(openTarget(wrapped), { pluginSlug: 'dcode', args: { a: 1 } });
    assert.deepEqual(openTarget(bare), { pluginSlug: 'dproject', args: {} });
    assert.deepEqual(openTarget(empty), { pluginSlug: 'dcode', args: {} });
});

test('the kernel intent router is used first, the manifest opener only as a fallback', async () => {
    const { openSourceItem, toOccurrence, CORE_TASKS } = await import('../sources.js');
    const task = toOccurrence('core.tasks', { ref: 'workspace-task:7', title: 'Rent', all_day: true, due_date: '2026-11-24', open_intent: { slug: 'core.tasks', args: { task: 7 } } });
    const seen = [];
    assert.equal(await openSourceItem({ openIntent: (i) => (seen.push(i), true) }, task), true);
    assert.deepEqual(seen, [{ slug: 'core.tasks', args: { task: 7 } }]);
    assert.equal(await openSourceItem({ openIntent: () => false }, task), CORE_TASKS);
    assert.equal(await openSourceItem({}, task), CORE_TASKS);
});
