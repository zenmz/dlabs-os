// node --test: window titles set by packages via ctx.window.setTitle.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { WINDOW_TITLE_MAX, cleanWindowTitle } from '../windowTitle.js';

test('title is normalized: edge spaces trimmed, runs of whitespace and newlines collapse to one space', () => {
    assert.equal(cleanWindowTitle('  Gedung\n  B  '), 'Gedung B');
});

test('empty or non-string title is rejected', () => {
    for (const raw of ['', '   ', null, undefined, 42, {}, ['a']]) {
        assert.equal(cleanWindowTitle(raw), null);
    }
});

test('overlong title is truncated', () => {
    assert.equal(cleanWindowTitle('x'.repeat(WINDOW_TITLE_MAX + 50)).length, WINDOW_TITLE_MAX);
});
