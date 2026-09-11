// node --test — logika Launchpad ("Applications").
//
// Komponen `desktop/Launchpad.svelte` tak tersentuh harness apa pun, jadi
// berkas ini satu-satunya jaring untuk: kategori tak dikenal (manifest plugin
// datang dari .zip pihak ketiga, isinya tak bisa diandalkan), peringkat hasil
// cari, dan navigasi panah di grid — tiga hal yang gagalnya senyap (hasil
// "kelihatan wajar" padahal salah), bukan lempar error.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import {
    ALL_CATEGORY,
    CATEGORIES,
    availableCategories,
    caretOwnsKey,
    categoryOf,
    filterApps,
    isGridNavKey,
    moveSelection,
} from '../launchpad.js';

const app = (slug, name, category, description = '') => ({ slug, name, category, description });

const APPS = [
    app('dcode', 'DCode', 'development', 'Editor kode & terminal'),
    app('dchat', 'DChat', 'communication', 'Pesan P2P terenkripsi'),
    app('dproject', 'DProject', 'productivity', 'Manajemen proyek dan modul'),
    app('dmarket', 'DMarket', 'marketplace', 'Etalase & pembelian lisensi'),
    app('dsystem', 'DSystem', 'system', 'Pengaturan sistem'),
];

test('categoryOf: nilai dikenal lolos apa adanya', () => {
    assert.equal(categoryOf({ category: 'development' }), 'development');
    assert.equal(categoryOf({ category: 'system' }), 'system');
});

test('categoryOf: normalisasi spasi & huruf besar', () => {
    assert.equal(categoryOf({ category: '  Development ' }), 'development');
});

test('categoryOf: kategori tak dikenal / tak ada / bukan string → other', () => {
    assert.equal(categoryOf({ category: 'finance' }), 'other');
    assert.equal(categoryOf({}), 'other');
    assert.equal(categoryOf({ category: 42 }), 'other');
    assert.equal(categoryOf(null), 'other');
});

test('availableCategories: hanya kategori terisi, "Semua" selalu di depan', () => {
    const keys = availableCategories(APPS).map((c) => c.key);
    assert.equal(keys[0], ALL_CATEGORY.key);
    assert.ok(!keys.includes('other'), 'kategori kosong tidak boleh muncul');
    assert.deepEqual(
        keys.slice(1),
        CATEGORIES.filter((c) => c.key !== 'other').map((c) => c.key),
        'urutan tab ikut urutan CATEGORIES, bukan urutan app'
    );
});

test('availableCategories: app tanpa kategori memunculkan tab Lainnya', () => {
    const keys = availableCategories([app('x', 'X', undefined)]).map((c) => c.key);
    assert.deepEqual(keys, ['all', 'other']);
});

test('availableCategories: daftar kosong → cuma "Semua"', () => {
    assert.deepEqual(availableCategories([]).map((c) => c.key), ['all']);
    assert.deepEqual(availableCategories(undefined).map((c) => c.key), ['all']);
});

test('filterApps: query kosong mempertahankan urutan masukan (urutan dock)', () => {
    const out = filterApps(APPS, '', 'all');
    assert.deepEqual(out.map((a) => a.slug), APPS.map((a) => a.slug));
});

test('filterApps: query kosong TIDAK mengembalikan array yang sama (agar aman dimutasi pemanggil)', () => {
    const out = filterApps(APPS, '');
    assert.notEqual(out, APPS);
});

test('filterApps: kategori menyaring', () => {
    assert.deepEqual(filterApps(APPS, '', 'communication').map((a) => a.slug), ['dchat']);
});

test('filterApps: pencarian case-insensitive di nama', () => {
    assert.deepEqual(filterApps(APPS, 'dCoDe').map((a) => a.slug), ['dcode']);
});

test('filterApps: cocok lewat deskripsi juga', () => {
    assert.deepEqual(filterApps(APPS, 'terenkripsi').map((a) => a.slug), ['dchat']);
});

test('filterApps: prefix nama menang atas substring, substring menang atas deskripsi', () => {
    const list = [
        app('zzz', 'Zeta', 'other', 'punya kata market di deskripsi'),
        app('submarket', 'Submarket', 'other', ''),
        app('dmarket', 'DMarket', 'marketplace', ''),
    ];
    // 'mark' cuma substring di dua nama pertama; 'dmark' prefix di DMarket.
    // Peringkat: prefix(0) → substring(1) → deskripsi(2).
    assert.deepEqual(
        filterApps(list, 'mark').map((a) => a.slug),
        ['dmarket', 'submarket', 'zzz'],
        'peringkat sama (substring) → nama terpendek menang; deskripsi selalu paling bawah'
    );
    assert.deepEqual(
        filterApps(list, 'dmark').map((a) => a.slug),
        ['dmarket'],
        'prefix nama/slug'
    );
});

test('filterApps: peringkat sama → nama terpendek menang', () => {
    // Kasus nyata yang memicu aturan ini: 'mark' dulu menaruh "DMarket
    // Governance" di atas "DMarket" karena urutan dock, sehingga Enter membuka
    // app yang paling tak spesifik.
    const list = [
        app('gov', 'DMarket Governance', 'marketplace'),
        app('dmarket', 'DMarket', 'marketplace'),
        app('ops', 'DMarket Ops', 'marketplace'),
    ];
    assert.deepEqual(filterApps(list, 'dmarket').map((a) => a.slug), ['dmarket', 'ops', 'gov']);
});

test('filterApps: nama sama panjang → urutan masukan jadi tiebreak terakhir (sort deterministik)', () => {
    const list = [app('b', 'Beta app', 'other'), app('a', 'Zeta app', 'other')];
    assert.deepEqual(filterApps(list, 'app').map((a) => a.slug), ['b', 'a']);
});

test('filterApps: query + kategori dipakai bersamaan', () => {
    assert.deepEqual(filterApps(APPS, 'd', 'system').map((a) => a.slug), ['dsystem']);
});

test('filterApps: tak ada yang cocok → array kosong', () => {
    assert.deepEqual(filterApps(APPS, 'tidakada'), []);
});

test('moveSelection: kanan/kiri clamp di tepi daftar', () => {
    assert.equal(moveSelection(0, 'ArrowRight', 4, 5), 1);
    assert.equal(moveSelection(4, 'ArrowRight', 4, 5), 4);
    assert.equal(moveSelection(0, 'ArrowLeft', 4, 5), 0);
});

test('moveSelection: bawah/atas melompat satu baris', () => {
    assert.equal(moveSelection(0, 'ArrowDown', 4, 10), 4);
    assert.equal(moveSelection(5, 'ArrowUp', 4, 10), 1);
});

test('moveSelection: di baris pertama, ArrowUp diam di tempat', () => {
    assert.equal(moveSelection(2, 'ArrowUp', 4, 10), 2);
});

test('moveSelection: baris terakhir tak penuh — ArrowDown tak melompat ke index yang tak ada', () => {
    // 4 kolom, 6 item: baris kedua cuma berisi index 4 & 5.
    assert.equal(moveSelection(1, 'ArrowDown', 4, 6), 5);
    assert.equal(moveSelection(2, 'ArrowDown', 4, 6), 2, 'kolom 3 tak punya pasangan di baris bawah → diam');
    assert.equal(moveSelection(5, 'ArrowDown', 4, 6), 5);
});

test('moveSelection: belum ada seleksi (-1) → tombol navigasi memilih item pertama', () => {
    assert.equal(moveSelection(-1, 'ArrowDown', 4, 6), 0);
    assert.equal(moveSelection(-1, 'ArrowRight', 4, 6), 0);
    assert.equal(moveSelection(-1, 'End', 4, 6), 5);
});

test('moveSelection: Home/End ke ujung daftar', () => {
    assert.equal(moveSelection(3, 'Home', 4, 9), 0);
    assert.equal(moveSelection(3, 'End', 4, 9), 8);
});

test('moveSelection: daftar kosong → -1 (tak ada yang bisa dipilih)', () => {
    assert.equal(moveSelection(0, 'ArrowDown', 4, 0), -1);
});

test('moveSelection: cols 0/NaN diperlakukan sebagai 1 kolom, bukan pembagi nol', () => {
    assert.equal(moveSelection(0, 'ArrowDown', 0, 3), 1);
    assert.equal(moveSelection(0, 'ArrowDown', NaN, 3), 1);
});

test('moveSelection: tombol lain tidak menggeser seleksi', () => {
    assert.equal(moveSelection(2, 'a', 4, 9), 2);
    assert.equal(moveSelection(2, 'Enter', 4, 9), 2);
});

test('isGridNavKey: hanya tombol navigasi', () => {
    for (const k of ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Home', 'End']) {
        assert.ok(isGridNavKey(k), k);
    }
    for (const k of ['Enter', 'Escape', 'a', ' ']) {
        assert.ok(!isGridNavKey(k), k);
    }
});

// caretOwnsKey — pembagian tombol antara kursor teks & grid. Aturan pertama
// ("ada query → semua ←/→ milik teks") lolos build, lolos review, dan baru
// ketahuan salah saat panel benar-benar dipakai: ←/→ jadi mati total begitu
// user mengetik. Karena itu aturannya sekarang punya tes sendiri.
const caret = (start, end, length) => ({ selectionStart: start, selectionEnd: end, length });

test('caretOwnsKey: fokus bukan di kolom teks → semua tombol milik grid', () => {
    for (const k of ['ArrowLeft', 'ArrowRight', 'Home', 'End', 'ArrowUp', 'ArrowDown']) {
        assert.equal(caretOwnsKey(k, null), false, k);
    }
});

test('caretOwnsKey: caret di ujung kanan → ArrowRight/End milik grid', () => {
    const c = caret(4, 4, 4);
    assert.equal(caretOwnsKey('ArrowRight', c), false);
    assert.equal(caretOwnsKey('End', c), false);
    assert.equal(caretOwnsKey('ArrowLeft', c), true, 'masih ada teks di kiri');
    assert.equal(caretOwnsKey('Home', c), true);
});

test('caretOwnsKey: caret di ujung kiri → ArrowLeft/Home milik grid', () => {
    const c = caret(0, 0, 4);
    assert.equal(caretOwnsKey('ArrowLeft', c), false);
    assert.equal(caretOwnsKey('Home', c), false);
    assert.equal(caretOwnsKey('ArrowRight', c), true);
});

test('caretOwnsKey: kolom kosong → tak ada teks untuk dijelajahi, semua milik grid', () => {
    const c = caret(0, 0, 0);
    for (const k of ['ArrowLeft', 'ArrowRight', 'Home', 'End']) {
        assert.equal(caretOwnsKey(k, c), false, k);
    }
});

test('caretOwnsKey: ada teks tersorot → tombol horizontal milik teks', () => {
    const c = caret(0, 4, 4);
    assert.equal(caretOwnsKey('ArrowLeft', c), true);
    assert.equal(caretOwnsKey('ArrowRight', c), true);
    assert.equal(caretOwnsKey('Home', c), true);
    assert.equal(caretOwnsKey('End', c), true);
});

test('caretOwnsKey: ↑/↓ tak pernah milik teks (kolomnya satu baris)', () => {
    for (const c of [caret(0, 0, 4), caret(2, 2, 4), caret(0, 4, 4)]) {
        assert.equal(caretOwnsKey('ArrowUp', c), false);
        assert.equal(caretOwnsKey('ArrowDown', c), false);
    }
});
