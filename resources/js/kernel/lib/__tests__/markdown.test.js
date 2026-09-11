// node --test — markdown seluruh DLabsOS, diuji terhadap `marked` SUNGGUHAN.
//
// Bukan mock: yang sedang dijaga adalah perilaku parser (mana yang jadi token
// html, mana yang jadi href), dan mock hanya akan menguji anggapan saya sendiri.
//
// Berkas ini satu-satunya penjaga aturan render markdown untuk EMPAT pemanggil
// (dproject/OverviewTab, dchitchat/ChatPanel, dcode/FileViewer, widgets/ai-chat).
// Keempatnya `.svelte` dan tak tersentuh harness ini, jadi kalau aturan di sini
// longgar, tak ada jaring lain di bawahnya.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { marked, Renderer } from 'marked';

import { escapeHtml, isSafeHref, safeRenderer } from '../markdown.js';

// Instance sendiri supaya konfigurasi tes tak bocor antar berkas tes.
const md = marked.setOptions({});
md.use({ gfm: true, breaks: true, renderer: safeRenderer({ Renderer }) });

const render = (text) => md.parse(text);

test('HTML mentah tak pernah jadi elemen sungguhan', () => {
    const blok = render('<script>alert(1)</script>');
    assert.ok(!blok.includes('<script'));
    assert.ok(blok.includes('&lt;script&gt;'));

    assert.ok(!render('<div onclick="x">blok</div>').includes('<div'));

    // Inline, bukan cuma blok — ini yang paling gampang lolos.
    const inline = render('teks <img src=x onerror=alert(1)> lanjut');
    assert.ok(!inline.includes('<img'));
    assert.ok(inline.includes('teks'));
    assert.ok(inline.includes('lanjut'));
});

/**
 * Membuang blok HTML (`renderer.html = () => ''`, pola LAMA repo ini) TIDAK cuma
 * menghapus tagnya: marked melahap blok sampai batas blok, jadi teks di sekitarnya
 * ikut lenyap. Untuk catatan yang diketik user itu berarti menelan isi tulisannya
 * diam-diam — persis kelas cacat yang berulang kali ditolak di repo ini.
 */
test('tak ada teks catatan yang hilang diam-diam gara-gara satu tag', () => {
    const sebaris = render('<script>alert(1)</script> dan teks');
    assert.ok(sebaris.includes('dan teks'));

    const sekalimat = render('<catatan internal> lanjut kalimat');
    assert.ok(sekalimat.includes('lanjut kalimat'));

    // Yang paling merugikan: baris SESUDAH blok ikut hilang.
    const banyakBaris = render('baris satu\n<div>x</div>\nbaris tiga');
    assert.ok(banyakBaris.includes('baris satu'));
    assert.ok(banyakBaris.includes('baris tiga'));
});

// Bahan nyata dcode: README yang membungkus logo/badge dalam <div align="center">.
// Dengan pola lama SELURUH blok itu lenyap tanpa jejak — user menyangka README-nya
// memang begitu. Ini kasus yang paling sering kena orang, jadi dikunci utuh.
test('pratinjau README: tak ada bagian yang lenyap gara-gara blok HTML', () => {
    const html = render('# Judul\n\n<div align="center">\n  <b>DLabsOS</b> — kernel desktop\n</div>\n\n## Instalasi\n\nJalankan perintah.');

    assert.ok(html.includes('<h1>Judul</h1>'));
    assert.ok(html.includes('<h2>Instalasi</h2>'));
    assert.ok(html.includes('Jalankan perintah.'));
    // Teks di DALAM blok pun harus ikut terbawa (harfiah, jadi tag di tengahnya
    // ikut kelihatan — karena itu dicek per potongan, bukan satu kalimat utuh).
    assert.ok(html.includes('DLabsOS'));
    assert.ok(html.includes('kernel desktop'));
    assert.ok(html.includes('&lt;div align="center"&gt;'));
    assert.ok(!html.includes('<div align'));
});

// Blok kode berpagar bukan token html — kalau ikut ter-escape dua kali, contoh
// kode di README/balasan model tampil sebagai `&amp;lt;div&amp;gt;`.
test('fenced code block tetap kode, tak ter-escape ganda', () => {
    const html = render('teks\n\n```html\n<div>ini kode</div>\n```\n\nsesudah kode');

    assert.ok(html.includes('<pre><code'));
    assert.ok(html.includes('&lt;div&gt;ini kode&lt;/div&gt;'));
    assert.ok(!html.includes('&amp;lt;'));
    assert.ok(html.includes('sesudah kode'));
});

test('tautan berskema tak dikenal turun jadi teks, bukan hilang', () => {
    for (const jahat of ['javascript:alert(1)', 'JaVaScript:alert(1)', 'data:text/html,x', 'vbscript:x']) {
        const html = render(`[klik](${jahat})`);
        assert.ok(!html.includes('href'), `${jahat} masih jadi tautan`);
        assert.ok(html.includes('klik'), `${jahat} ikut menghapus teksnya`);
    }
});

test('skema yang wajar tetap jadi tautan', () => {
    assert.ok(render('[a](https://x.test/y)').includes('href="https://x.test/y"'));
    assert.ok(render('[b](http://x.test)').includes('href="http://x.test"'));
    assert.ok(render('[c](mailto:x@y.test)').includes('href="mailto:x@y.test"'));
    assert.ok(render('[d](/lokal)').includes('href="/lokal"'));
    assert.ok(render('[e](#bagian)').includes('href="#bagian"'));
    // Autolink lewat jalur yang sama.
    assert.ok(render('lihat https://x.test').includes('href="https://x.test"'));
});

test('gambar ikut disaring; yang ditolak menyisakan teks alt', () => {
    assert.ok(render('![i](https://x.test/i.png)').includes('src="https://x.test/i.png"'));

    const ditolak = render('![peta situs](javascript:alert(1))');
    assert.ok(!ditolak.includes('src'));
    assert.ok(ditolak.includes('peta situs'));
});

test('escaping href tetap milik marked, bukan rakitan sendiri', () => {
    // Delegasi ke renderer bawaan: kutip di href harus ter-encode, kalau tidak
    // atributnya bisa ditutup lebih awal dan disusupi handler.
    const html = render('[q](https://x.test/a"onmouseover="alert(1))');
    assert.ok(!html.includes('onmouseover="alert'));
    assert.ok(html.includes('%22'));
});

test('markdown biasa tak berubah sama sekali', () => {
    const html = render('**tebal** dan `kode`\n\n- satu\n- dua');
    assert.ok(html.includes('<strong>tebal</strong>'));
    assert.ok(html.includes('<code>kode</code>'));
    assert.ok(html.includes('<li>satu</li>'));
});

/**
 * `marked.use()` memutasi instance SINGLETON: di browser keempat panel berbagi
 * satu modul, jadi konfigurasi panel yang di-mount paling akhir berlaku untuk
 * semuanya. Selama tiap panel memasang renderer dari helper yang SAMA, urutan
 * mount tak berpengaruh — itu yang dikunci di sini, meniru dua panel berurutan.
 */
test('urutan mount antar panel tak mengubah hasil render', () => {
    const contoh = 'baris satu\n<div>x</div>\nbaris tiga\n\n[klik](javascript:alert(1))';
    const sebelum = render(contoh);

    // Panel kedua di-mount: memanggil .use() lagi pada singleton yang sama.
    md.use({ gfm: true, breaks: true, renderer: safeRenderer({ Renderer }) });

    assert.equal(render(contoh), sebelum);
});

test('escapeHtml diekspor untuk fallback pra-marked di keempat pemanggil', () => {
    assert.equal(escapeHtml('<b>&</b>'), '&lt;b&gt;&amp;&lt;/b&gt;');
    // Ampersand duluan, kalau tidak `<` jadi `&amp;lt;`.
    assert.equal(escapeHtml('&lt;'), '&amp;lt;');
    assert.equal(escapeHtml(null), '');
});

test('isSafeHref: daftar IZIN, dan nilai kosong tak dianggap aman diam-diam', () => {
    assert.equal(isSafeHref('  https://x.test '), true);
    assert.equal(isSafeHref('mailto:a@b.c'), true);
    assert.equal(isSafeHref('javascript:alert(1)'), false);
    assert.equal(isSafeHref('file:///etc/passwd'), false);
    assert.equal(isSafeHref(null), false);
    assert.equal(isSafeHref(''), false);
});
