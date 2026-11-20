// node --test: Today-card reminder loop clock helpers (the widget lives in widgets/DCalendar; widget tests are not globbed by test:js).
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { earlyRetryDelay, skewFrom } from '../../../../../widgets/DCalendar/frontend/lib/reminderLoop.js';

test('skew is server minus local, so a server ahead of the laptop is positive', () => {
    const local = Date.parse('2026-11-24T06:50:00.000Z');
    assert.equal(skewFrom('2026-11-24T06:50:03.000Z', local), 3000);
    assert.equal(skewFrom('2026-11-24T06:49:58.500Z', local), -1500);
    assert.equal(skewFrom('not a date', local), null);
    assert.equal(skewFrom(undefined, local), null);
});

test('an early claim retries at the server due time, never sooner than the floor', () => {
    const local = Date.parse('2026-11-24T06:49:50.000Z');
    // laptop 2 s behind the server: due in 8 s of server time
    assert.equal(earlyRetryDelay('2026-11-24T06:50:00.000Z', local, 2000), 8000);
    // laptop ahead: the server still has 30 s to go
    assert.equal(earlyRetryDelay('2026-11-24T06:50:00.000Z', local, -20000), 30000);
    // already due by the server clock: the floor keeps it from spinning
    assert.equal(earlyRetryDelay('2026-11-24T06:50:00.000Z', local, 15000), 5000);
});
