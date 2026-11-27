// node --test: "Stack Widgets to the Right" packs rail cards flush on the right with no gap.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { stackRailsRight, GRID_COLS } from '../widgetLayoutStore.js';

const rail = (slug, id, order, colSpan, rowSpan) => ({ slug, id, kind: 'rail', order, grid: { colSpan, rowSpan } });
const overlay = (slug, id, colSpan, rowSpan) => ({ slug, id, kind: 'overlay', grid: { colSpan, rowSpan } });

const calendar = rail('dcalendar-today', 'today', 0, 4, 3);
const metrics = rail('metrics', 'overview', 1, 4, 4);
const bell = rail('notify-bell', 'bell', 3, 4, 3);

test('stackRailsRight: rails stack by order with no gap against the right edge', () => {
    const next = stackRailsRight([bell, metrics, calendar], {});
    assert.deepEqual(next['dcalendar-today:today'], { col: 20, row: 0, colSpan: 4, rowSpan: 3 });
    assert.deepEqual(next['metrics:overview'], { col: 20, row: 3, colSpan: 4, rowSpan: 4 });
    assert.deepEqual(next['notify-bell:bell'], { col: 20, row: 7, colSpan: 4, rowSpan: 3 });
});

test('stackRailsRight: keeps user sizes and aligns wider cards to the right edge', () => {
    const next = stackRailsRight([calendar, metrics], { 'metrics:overview': { col: 3, row: 9, colSpan: 6, rowSpan: 5 } });
    assert.deepEqual(next['metrics:overview'], { col: GRID_COLS - 6, row: 3, colSpan: 6, rowSpan: 5 });
});

test('stackRailsRight: hidden rails keep their flag and leave no hole', () => {
    const next = stackRailsRight([calendar, metrics, bell], { 'metrics:overview': { hidden: true } });
    assert.deepEqual(next['metrics:overview'], { hidden: true });
    assert.equal(next['notify-bell:bell'].row, 3);
});

test('stackRailsRight: an overlay stays put unless the stack covers it', () => {
    const chat = overlay('ai-chat', 'panel', 10, 5);
    const clock = overlay('greeting', 'greeting', 6, 4);
    const layout = { 'ai-chat:panel': { col: 6, row: 8 }, 'greeting:greeting': { col: 17, row: 0 } };
    const next = stackRailsRight([calendar, chat, clock], layout);
    assert.deepEqual([next['ai-chat:panel'].col, next['ai-chat:panel'].row], [6, 8]);
    const g = next['greeting:greeting'];
    assert.ok(g.col + g.colSpan <= 20 || g.row >= 3, 'greeting moved off the stacked calendar');
});

test('railsAreStacked: false on the spaced default, true right after stacking, false again after a tidy', async () => {
    const { railsAreStacked, defaultWidgetLayout } = await import('../widgetLayoutStore.js');
    const surfaces = [calendar, metrics, bell];
    assert.equal(railsAreStacked(surfaces, {}), false);
    const stacked = stackRailsRight(surfaces, {});
    assert.equal(railsAreStacked(surfaces, stacked), true);
    assert.equal(railsAreStacked(surfaces, defaultWidgetLayout({ ...stacked, 'metrics:overview': { ...stacked['metrics:overview'], hidden: true } })), false);
    assert.deepEqual(defaultWidgetLayout({ ...stacked, 'metrics:overview': { hidden: true } }), { 'metrics:overview': { hidden: true } });
});

test('railsAreStacked: moving one card by hand makes the menu offer Stack again', async () => {
    const { railsAreStacked } = await import('../widgetLayoutStore.js');
    const surfaces = [calendar, metrics, bell];
    const stacked = stackRailsRight(surfaces, {});
    assert.equal(railsAreStacked(surfaces, { ...stacked, 'notify-bell:bell': { ...stacked['notify-bell:bell'], row: 11 } }), false);
});
