// node --test: Calendar/Scheduler layout helpers.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import {
    columnOf,
    dateLabel,
    layoutLanes,
    monthCells,
    monthLabel,
    offHourBands,
    resizeEnd,
    shiftRange,
    snapHour,
    weekdayLabels,
} from '../calendarLayout.js';

test('weekday labels follow the locale and week start', () => {
    assert.deepEqual(weekdayLabels('en', 0), ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']);
    assert.deepEqual(weekdayLabels('en', 1)[0], 'Mon');
    assert.deepEqual(weekdayLabels('en', 1)[6], 'Sun');
    assert.equal(weekdayLabels('id', 1)[0], 'Sen');
});

test('month label comes from Intl, not a fixed list', () => {
    assert.equal(monthLabel('en', 2026, 10), 'November 2026');
    assert.equal(monthLabel('id', 2026, 10), 'November 2026');
    assert.equal(monthLabel('en', 2026, 0), 'January 2026');
    assert.match(monthLabel('id', 2026, 0), /^Januari 2026$/);
});

test('date label is stable regardless of the host time zone', () => {
    const label = dateLabel('en', '2026-11-23');
    assert.match(label, /Mon/);
    assert.match(label, /23/);
});

test('month grid starts on the configured week start', () => {
    // 1 Nov 2026 is a Sunday.
    const sun = monthCells(2026, 10, 0);
    assert.equal(sun.length, 42);
    assert.equal(sun[0].key, '2026-11-01');
    const mon = monthCells(2026, 10, 1);
    assert.equal(mon[0].key, '2026-10-26');
    assert.equal(mon[0].inMonth, false);
    assert.equal(mon[6].key, '2026-11-01');
    assert.equal(mon[6].inMonth, true);
});

test('lanes: overlapping events sit side by side, touching ones stay full width', () => {
    const ev = [
        { start: 10, end: 11 },
        { start: 10.5, end: 11.5 },
        { start: 11.5, end: 12 },
    ];
    assert.deepEqual(layoutLanes(ev), [
        { lane: 0, lanes: 2 },
        { lane: 1, lanes: 2 },
        { lane: 0, lanes: 1 },
    ]);
});

test('lanes: a freed lane is reused inside one cluster', () => {
    const ev = [
        { start: 9, end: 12 },
        { start: 9, end: 10 },
        { start: 10, end: 11 },
    ];
    assert.deepEqual(layoutLanes(ev), [
        { lane: 0, lanes: 2 },
        { lane: 1, lanes: 2 },
        { lane: 1, lanes: 2 },
    ]);
});

test('lanes: three-way overlap and empty input', () => {
    const l = layoutLanes([{ start: 1, end: 3 }, { start: 1, end: 3 }, { start: 2, end: 4 }]);
    assert.deepEqual(l.map((x) => x.lanes), [3, 3, 3]);
    assert.deepEqual(new Set(l.map((x) => x.lane)), new Set([0, 1, 2]));
    assert.deepEqual(layoutLanes([]), []);
});

test('lanes accept custom accessors (all-day column spans)', () => {
    const spans = [{ col: 0, span: 3 }, { col: 2, span: 2 }, { col: 4, span: 1 }];
    const l = layoutLanes(spans, (s) => s.col, (s) => s.col + s.span);
    assert.deepEqual(l.map((x) => x.lane), [0, 1, 0]);
});

test('snap, shift and resize keep ranges inside the visible hours', () => {
    assert.equal(snapHour(9.13), 9.25);
    assert.equal(snapHour(9.4, 30), 9.5);
    assert.deepEqual(shiftRange(9, 10, 1.5, 0, 24), { start: 10.5, end: 11.5 });
    assert.deepEqual(shiftRange(22, 23.5, 3, 0, 24), { start: 22.5, end: 24 });
    assert.deepEqual(shiftRange(1, 2, -3, 0, 24), { start: 0, end: 1 });
    assert.equal(resizeEnd(9, 10, -2, 0.25, 24), 9.25);
    assert.equal(resizeEnd(9, 10, 20, 0.25, 24), 24);
});

test('column: date wins over day index', () => {
    const dates = ['2026-11-23', '2026-11-24'];
    assert.equal(columnOf({ date: '2026-11-24', day: 0 }, dates), 1);
    assert.equal(columnOf({ date: '2026-12-01' }, dates), -1);
    assert.equal(columnOf({ day: 3 }, null), 3);
});

test('off-hour bands', () => {
    assert.deepEqual(offHourBands({ start: 9, end: 17 }, 7, 20), [{ start: 7, end: 9 }, { start: 17, end: 20 }]);
    assert.deepEqual(offHourBands({ start: 6, end: 22 }, 7, 20), []);
    assert.deepEqual(offHourBands(null, 0, 24), [{ start: 0, end: 24 }]);
});
