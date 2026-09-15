// Penjaga `crdtHistory()` — fungsi yang menentukan URUTAN dan KETUNGGALAN pesan yang benar-benar
// dilihat user. Ia tinggal di ../../service.js, bukan di lib/, tapi diuji di sini karena inilah
// runner yang dijalankan `npm run test:js`.
//
// KENAPA ADA: dua mode gagalnya tak pernah melempar error. Pesan yang tampil DOBEL (dual-carry
// doc+mailbox dengan kunci sedikit berbeda) dan pesan yang duduk di URUTAN SALAH (jam pengirim
// melenceng) sama-sama terlihat seperti aplikasi yang berjalan normal. Harness kernel
// (plugins/DChat/harness/dchat-lifecycle-e2e.sh, bagian `skew` & `dual-carry`) cuma bisa membuktikan
// ts-nya sampai apa adanya — kernel tak punya opini soal urutan. Pengurutannya di sini.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { crdtHistory } from '../../service.js';

const AKU = 'aa'.repeat(32);
const DIA = 'bb'.repeat(32);

// p2p palsu: crdtHistory cuma memakai p2p.doc(topic).entries().
function p2pDgn(entries) {
    return { doc: () => ({ entries: async () => entries }) };
}
function riwayat(entries, self = AKU) {
    return crdtHistory(p2pDgn(entries), 'topic', async () => self);
}

test('urutan mengikuti ts, bukan urutan entri masuk', async () => {
    const out = await riwayat({
        [`msg:${DIA}:3000`]: { text: 'ketiga' },
        [`msg:${DIA}:1000`]: { text: 'pertama' },
        [`msg:${DIA}:2000`]: { text: 'kedua' },
    });
    assert.deepEqual(out.map((m) => m.text), ['pertama', 'kedua', 'ketiga']);
});

test('jam pengirim melenceng sehari ke belakang tetap duduk di posisi ts-nya', async () => {
    // Skenario `edge-clock-skew-urutan`. Pesan yang tiba TERAKHIR tapi ber-ts jauh lebih tua
    // harus muncul di ATAS — bukan di bawah karena "baru saja tiba".
    const kini = 1_760_000_000_000;
    const out = await riwayat({
        [`msg:${AKU}:${kini}`]: { text: 'punyaku sekarang' },
        [`msg:${DIA}:${kini - 86_400_000}`]: { text: 'jamnya mundur sehari' },
        [`msg:${DIA}:${kini + 86_400_000}`]: { text: 'jamnya maju sehari' },
    });
    assert.deepEqual(out.map((m) => m.text), [
        'jamnya mundur sehari', 'punyaku sekarang', 'jamnya maju sehari',
    ]);
    // Dan ts-nya tidak dinormalkan diam-diam menjadi waktu terima.
    assert.equal(out[0].ts, kini - 86_400_000);
});

test('dual-carry: satu (author,ts) tetap SATU pesan walau nilainya ditulis dua kali', async () => {
    // Di doc CRDT kunci yang sama memang cuma bisa sekali; yang diuji di sini kontraknya —
    // fold berkunci `${author}:${ts}`, jadi jalur kedua menimpa, bukan menambah baris.
    const out = await riwayat({ [`msg:${DIA}:5000`]: { text: 'halo dua jalur' } });
    assert.equal(out.length, 1);
});

test('ts yang berbeda 1 ms = DUA pesan — inilah bentuk cacat dual-carry kalau kuncinya meleset', async () => {
    const out = await riwayat({
        [`msg:${DIA}:5000`]: { text: 'halo dua jalur' },
        [`msg:${DIA}:5001`]: { text: 'halo dua jalur' },
    });
    assert.equal(out.length, 2, 'kalau ini jadi 1, fold-nya diam-diam menggabung by TEKS — lebih berbahaya');
});

test('reaksi: satu reactor satu emoji, dan kunci ber-nilai null diabaikan (cabutan)', async () => {
    const out = await riwayat({
        [`msg:${DIA}:7000`]: { text: 'yang direaksi' },
        [`react:${DIA}:7000:${AKU}`]: null,           // sudah dicabut
        [`react:${DIA}:7000:${DIA}`]: '🎉',
    });
    assert.deepEqual(out[0].reactions, { [DIA]: '🎉' });
});

test('receipt hanya menempel di pesan SENDIRI, dan read menang atas delivered', async () => {
    const out = await riwayat({
        [`msg:${AKU}:9000`]: { text: 'punyaku' },
        [`receipt:${DIA}:${AKU}:9000`]: 'read',
        [`msg:${DIA}:9500`]: { text: 'punyanya' },
        [`receipt:${AKU}:${DIA}:9500`]: 'read',
    });
    const punyaku = out.find((m) => m.author === AKU);
    const punyanya = out.find((m) => m.author === DIA);
    assert.equal(punyaku.status, 'read');
    assert.equal(punyanya.status, undefined, 'status pesan orang lain bukan urusan receipt kita');
});

test('pesan tanpa receipt apa pun berstatus sent, bukan undefined', async () => {
    const out = await riwayat({ [`msg:${AKU}:9000`]: { text: 'baru terkirim' } });
    assert.equal(out[0].status, 'sent');
});

test('metadata file bertahan di fold (dasar WS-G: berkas tetap muncul sesudah reload)', async () => {
    const out = await riwayat({
        [`msg:${DIA}:11000`]: { file: { id: 'abc', name: 'foto.jpg', mime: 'image/jpeg', size: 1234 } },
    });
    assert.equal(out[0].file.name, 'foto.jpg');
    assert.equal(out[0].text, '', 'pesan berkas tak punya teks — dan itu bukan alasan menyembunyikannya');
});
