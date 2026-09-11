// node --test — helper log kernel. Yang dijaga: format pesan konsisten
// `[scope] pesan`, dan `swallow()`/`safeCall()` betul-betul TIDAK melempar ulang
// (itu tujuannya dipakai di .catch()/pembungkus listener — kalau ia rethrow,
// pemanggilnya balik jadi unhandled rejection / exception, meniadakan gunanya).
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

test('warn() menulis console.warn dengan format [scope] pesan + error', () => {
    const capture = captureConsoleWarn();
    try {
        const err = new Error('boom');
        warn('dockStore', 'gagal menyimpan urutan dock', err);
        assert.equal(capture.calls.length, 1);
        assert.equal(capture.calls[0][0], '[dockStore] gagal menyimpan urutan dock');
        assert.equal(capture.calls[0][1], err);
    } finally {
        capture.restore();
    }
});

test('swallow() mengembalikan fungsi (bukan langsung memanggil warn)', () => {
    const capture = captureConsoleWarn();
    try {
        const handler = swallow('themeStore', 'gagal memuat tema');
        assert.equal(typeof handler, 'function');
        assert.equal(capture.calls.length, 0, 'belum boleh log sebelum handler dipanggil');
    } finally {
        capture.restore();
    }
});

test('swallow() cocok dipasang di .catch() dan tidak melempar ulang', async () => {
    const capture = captureConsoleWarn();
    try {
        const err = new Error('network down');
        await Promise.reject(err).catch(swallow('backgroundStore', 'gagal menyimpan background'));
        assert.equal(capture.calls.length, 1);
        assert.equal(capture.calls[0][0], '[backgroundStore] gagal menyimpan background');
        assert.equal(capture.calls[0][1], err);
    } finally {
        capture.restore();
    }
});

test('safeCall() menjalankan fn dan tidak melempar ulang saat fn melempar', () => {
    const capture = captureConsoleWarn();
    try {
        let ran = false;
        assert.doesNotThrow(() => {
            safeCall('p2p', () => {
                ran = true;
                throw new Error('listener rusak');
            }, { type: 'change' });
        });
        assert.equal(ran, true);
        assert.equal(capture.calls.length, 1);
        assert.equal(capture.calls[0][0], '[p2p] listener error');
    } finally {
        capture.restore();
    }
});

test('safeCall() meneruskan arg ke fn dan tak melapor apa pun saat fn sukses', () => {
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
