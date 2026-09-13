// Unit test lib/window.js — jendela riwayat percakapan.
//
// Yang dijaga di sini bukan "fungsi slice bekerja", tapi dua mode gagal SENYAP: jendela yang
// mengambil pesan dari ujung yang salah (user melihat percakapan tertua, mengira riwayatnya
// rusak), dan `shown` tak masuk akal yang jatuh ke "render semuanya" — persis cacat yang
// modul ini ada untuk mencegahnya, dan tak satu pun menimbulkan error.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { windowMessages, WINDOW_STEP } from '../window.js';

const buat = (n) => Array.from({ length: n }, (_, i) => ({ id: i + 1 }));

test('mengambil pesan TERBARU (ekor), bukan yang tertua', () => {
    const w = windowMessages(buat(100), 10);
    assert.equal(w.list.length, 10);
    assert.equal(w.list[0].id, 91, 'jendela harus mulai dari pesan ke-91');
    assert.equal(w.list[9].id, 100, 'pesan terakhir wajib ikut — di situlah user membaca');
});

test('urutan di dalam jendela tetap lama→baru', () => {
    const ids = windowMessages(buat(50), 5).list.map((m) => m.id);
    assert.deepEqual(ids, [46, 47, 48, 49, 50]);
});

test('hiddenCount + panjang jendela = seluruh riwayat (tak ada pesan yang lenyap)', () => {
    const total = 2006; // ukuran thread realistis, bukan angka bulat yang kebetulan pas
    const w = windowMessages(buat(total), WINDOW_STEP);
    assert.equal(w.list.length + w.hiddenCount, total);
    assert.equal(w.hasOlder, true);
});

test('riwayat lebih pendek dari jendela → semuanya tampil, hasOlder false', () => {
    const w = windowMessages(buat(7), 60);
    assert.equal(w.list.length, 7);
    assert.equal(w.hiddenCount, 0);
    assert.equal(w.hasOlder, false, 'tak boleh menawarkan "muat lama" kalau tak ada yang lama');
});

test('tepat sebesar jendela → hasOlder false (batas, bukan off-by-one)', () => {
    const w = windowMessages(buat(60), 60);
    assert.equal(w.list.length, 60);
    assert.equal(w.hasOlder, false);
});

test('riwayat kosong aman', () => {
    const w = windowMessages([], 60);
    assert.deepEqual(w.list, []);
    assert.equal(w.hasOlder, false);
    assert.equal(w.hiddenCount, 0);
});

test('shown tak masuk akal JATUH KE WINDOW_STEP, bukan ke "render semuanya"', () => {
    // Inilah asersi yang menjaga cacat aslinya tak kembali lewat pintu belakang.
    for (const buruk of [0, -5, NaN, undefined, null, Infinity, 'enam puluh']) {
        const w = windowMessages(buat(500), buruk);
        assert.equal(w.list.length, WINDOW_STEP, `shown=${String(buruk)} tak boleh membuka seluruh riwayat`);
        assert.equal(w.hasOlder, true);
    }
});

test('bukan array (belum termuat) tak melempar', () => {
    const w = windowMessages(undefined, 60);
    assert.deepEqual(w.list, []);
    assert.equal(w.hasOlder, false);
});

test('shown pecahan dibulatkan ke bawah, tak pernah melebihi permintaan', () => {
    assert.equal(windowMessages(buat(100), 10.9).list.length, 10);
});
