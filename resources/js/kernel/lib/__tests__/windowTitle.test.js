// node --test — judul window yang diganti paket lewat ctx.window.setTitle.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { WINDOW_TITLE_MAX, cleanWindowTitle } from '../windowTitle.js';

test('judul dirapikan: spasi tepi dibuang, spasi beruntun dan baris baru jadi satu spasi', () => {
    assert.equal(cleanWindowTitle('  Gedung\n  B  '), 'Gedung B');
});

test('judul kosong atau bukan string ditolak', () => {
    for (const raw of ['', '   ', null, undefined, 42, {}, ['a']]) {
        assert.equal(cleanWindowTitle(raw), null);
    }
});

test('judul terlalu panjang dipotong', () => {
    assert.equal(cleanWindowTitle('x'.repeat(WINDOW_TITLE_MAX + 50)).length, WINDOW_TITLE_MAX);
});
