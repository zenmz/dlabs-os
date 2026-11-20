// node --test: kernel log helper. Guards the `[scope] message` format and that `swallow()`/`safeCall()` never rethrow.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { safeCall, swallow, warn } from '../log.js';

function captureConsoleWarn() {
    const calls = [];
    const original = console.warn;
    console.warn = (...args) => calls.push(args);
    return {
        calls,
        restore() {
            console.warn = original;
        },
    };
}

test('warn() writes console.warn in [scope] message + error format', () => {
    const capture = captureConsoleWarn();
    try {
        const err = new Error('boom');
        warn('dockStore', 'failed to save dock order', err);
        assert.equal(capture.calls.length, 1);
        assert.equal(capture.calls[0][0], '[dockStore] failed to save dock order');
        assert.equal(capture.calls[0][1], err);
    } finally {
        capture.restore();
    }
});

test('swallow() returns a function (does not call warn directly)', () => {
    const capture = captureConsoleWarn();
    try {
        const handler = swallow('themeStore', 'failed to load theme');
        assert.equal(typeof handler, 'function');
        assert.equal(capture.calls.length, 0, 'must not log before the handler is called');
    } finally {
        capture.restore();
    }
});

test('swallow() fits in .catch() and does not rethrow', async () => {
    const capture = captureConsoleWarn();
    try {
        const err = new Error('network down');
        await Promise.reject(err).catch(swallow('backgroundStore', 'failed to save background'));
        assert.equal(capture.calls.length, 1);
        assert.equal(capture.calls[0][0], '[backgroundStore] failed to save background');
        assert.equal(capture.calls[0][1], err);
    } finally {
        capture.restore();
    }
});

test('safeCall() runs fn and does not rethrow when fn throws', () => {
    const capture = captureConsoleWarn();
    try {
        let ran = false;
        assert.doesNotThrow(() => {
            safeCall('p2p', () => {
                ran = true;
                throw new Error('broken listener');
            }, { type: 'change' });
        });
        assert.equal(ran, true);
        assert.equal(capture.calls.length, 1);
        assert.equal(capture.calls[0][0], '[p2p] listener error');
    } finally {
        capture.restore();
    }
});

test('safeCall() forwards args to fn and reports nothing when fn succeeds', () => {
    const capture = captureConsoleWarn();
    try {
        let received = null;
        safeCall('license', (arg) => { received = arg; }, { productId: 'dlabsos-core' });
        assert.deepEqual(received, { productId: 'dlabsos-core' });
        assert.equal(capture.calls.length, 0);
    } finally {
        capture.restore();
    }
});
