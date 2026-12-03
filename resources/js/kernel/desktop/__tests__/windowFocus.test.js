// node --test: which window counts as "in front", the rule behind the dock click toggle.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { appDockState, isAppFocused, isWindowFocused } from '../windowFocus.js';

const win = (id, pluginSlug, zIndex, extra = {}) => ({ id, pluginSlug, zIndex, minimized: false, mode: 'normal', ...extra });

test('the topmost visible window is focused, the one behind it is not', () => {
    const list = [win('a', 'dchat', 5), win('b', 'dcode', 9)];
    assert.equal(isWindowFocused(list, null, 'b'), true);
    assert.equal(isWindowFocused(list, null, 'a'), false);
    assert.equal(isAppFocused(list, null, 'dcode'), true);
    assert.equal(isAppFocused(list, null, 'dchat'), false);
});

test('a minimized window is never focused, the next one down takes over', () => {
    const list = [win('a', 'dchat', 5), win('b', 'dcode', 9, { minimized: true })];
    assert.equal(isAppFocused(list, null, 'dcode'), false);
    assert.equal(isAppFocused(list, null, 'dchat'), true);
});

test('fullscreen windows are focused only inside their own space', () => {
    const list = [win('a', 'dchat', 5), win('f', 'dcode', 2, { mode: 'fullscreen' })];
    assert.equal(isAppFocused(list, 'f', 'dcode'), true);
    assert.equal(isAppFocused(list, 'f', 'dchat'), false);
    assert.equal(isAppFocused(list, null, 'dcode'), false);
});

test('an app with no windows is not focused', () => {
    assert.equal(isAppFocused([win('a', 'dchat', 5)], null, 'dssh'), false);
});

test('dock state: active, background, minimized, not running', () => {
    const list = [win('a', 'dchat', 5), win('b', 'dcode', 9), win('c', 'dssh', 3, { minimized: true })];
    assert.equal(appDockState(list, null, 'dcode'), 'active');
    assert.equal(appDockState(list, null, 'dchat'), 'background');
    assert.equal(appDockState(list, null, 'dssh'), 'minimized');
    assert.equal(appDockState(list, null, 'dmarket'), null);
});
