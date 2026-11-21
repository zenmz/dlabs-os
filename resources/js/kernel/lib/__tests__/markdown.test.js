// node --test: DLabsOS markdown, tested against the REAL `marked` (no mock).
// The only guard on markdown render rules for the four callers (dproject/OverviewTab, dchitchat/ChatPanel, dcode/FileViewer, widgets/ai-chat), none of which this harness touches.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { marked, Renderer } from 'marked';

import { escapeHtml, isSafeHref, safeRenderer } from '../markdown.js';

// Own instance so test config doesn't leak between files.
const md = marked.setOptions({});
md.use({ gfm: true, breaks: true, renderer: safeRenderer({ Renderer }) });

const render = (text) => md.parse(text);

test('raw HTML never becomes a real element', () => {
    const blok = render('<script>alert(1)</script>');
    assert.ok(!blok.includes('<script'));
    assert.ok(blok.includes('&lt;script&gt;'));

    assert.ok(!render('<div onclick="x">blok</div>').includes('<div'));

    // Inline, not just block: the easiest to slip through.
    const inline = render('teks <img src=x onerror=alert(1)> lanjut');
    assert.ok(!inline.includes('<img'));
    assert.ok(inline.includes('teks'));
    assert.ok(inline.includes('lanjut'));
});

/**
 * Dropping HTML blocks (`renderer.html = () => ''`, the old pattern) removes more than the tag: marked swallows up to the block boundary, silently eating the user's text.
 */
test('no note text silently disappears because of a single tag', () => {
    const sebaris = render('<script>alert(1)</script> dan teks');
    assert.ok(sebaris.includes('dan teks'));

    const sekalimat = render('<catatan internal> lanjut kalimat');
    assert.ok(sekalimat.includes('lanjut kalimat'));

    // Worst case: the line AFTER the block vanishes too.
    const banyakBaris = render('baris satu\n<div>x</div>\nbaris tiga');
    assert.ok(banyakBaris.includes('baris satu'));
    assert.ok(banyakBaris.includes('baris tiga'));
});

// Real dcode case: a README wrapping logo/badges in <div align="center">; the old pattern dropped the whole block silently, so it is locked in full.
test('README preview: no part vanishes because of an HTML block', () => {
    const html = render('# Judul\n\n<div align="center">\n  <b>DLabsOS</b> — kernel desktop\n</div>\n\n## Instalasi\n\nJalankan perintah.');

    assert.ok(html.includes('<h1>Judul</h1>'));
    assert.ok(html.includes('<h2>Instalasi</h2>'));
    assert.ok(html.includes('Jalankan perintah.'));
    // Text INSIDE the block must survive literally (tags show up, so check per fragment rather than one full sentence).
    assert.ok(html.includes('DLabsOS'));
    assert.ok(html.includes('kernel desktop'));
    assert.ok(html.includes('&lt;div align="center"&gt;'));
    assert.ok(!html.includes('<div align'));
});

// Fenced code isn't an html token; if double-escaped, README/model code samples would render as `&amp;lt;div&amp;gt;`.
test('fenced code block stays code, not double-escaped', () => {
    const html = render('teks\n\n```html\n<div>ini kode</div>\n```\n\nsesudah kode');

    assert.ok(html.includes('<pre><code'));
    assert.ok(html.includes('&lt;div&gt;ini kode&lt;/div&gt;'));
    assert.ok(!html.includes('&amp;lt;'));
    assert.ok(html.includes('sesudah kode'));
});

test('links with an unknown scheme degrade to text instead of vanishing', () => {
    for (const jahat of ['javascript:alert(1)', 'JaVaScript:alert(1)', 'data:text/html,x', 'vbscript:x']) {
        const html = render(`[klik](${jahat})`);
        assert.ok(!html.includes('href'), `${jahat} masih jadi tautan`);
        assert.ok(html.includes('klik'), `${jahat} ikut menghapus teksnya`);
    }
});

test('reasonable schemes stay links', () => {
    assert.ok(render('[a](https://x.test/y)').includes('href="https://x.test/y"'));
    assert.ok(render('[b](http://x.test)').includes('href="http://x.test"'));
    assert.ok(render('[c](mailto:x@y.test)').includes('href="mailto:x@y.test"'));
    assert.ok(render('[d](/lokal)').includes('href="/lokal"'));
    assert.ok(render('[e](#bagian)').includes('href="#bagian"'));
    // Autolinks go through the same path.
    assert.ok(render('lihat https://x.test').includes('href="https://x.test"'));
});

test('images are filtered too; rejected ones leave the alt text', () => {
    assert.ok(render('![i](https://x.test/i.png)').includes('src="https://x.test/i.png"'));

    const ditolak = render('![peta situs](javascript:alert(1))');
    assert.ok(!ditolak.includes('src'));
    assert.ok(ditolak.includes('peta situs'));
});

test('href escaping stays with marked, not hand-rolled', () => {
    // Delegates to the built-in renderer: quotes in href must be encoded, or the attribute could close early and be injected with a handler.
    const html = render('[q](https://x.test/a"onmouseover="alert(1))');
    assert.ok(!html.includes('onmouseover="alert'));
    assert.ok(html.includes('%22'));
});

test('plain markdown is unchanged', () => {
    const html = render('**tebal** dan `kode`\n\n- satu\n- dua');
    assert.ok(html.includes('<strong>tebal</strong>'));
    assert.ok(html.includes('<code>kode</code>'));
    assert.ok(html.includes('<li>satu</li>'));
});

/**
 * `marked.use()` mutates a SINGLETON: in the browser the four panels share one module, so the last mounted panel's config wins.
 * As long as every panel installs the renderer from the SAME helper, mount order doesn't matter; this simulates two panels in sequence.
 */
test('panel mount order does not change the render result', () => {
    const contoh = 'baris satu\n<div>x</div>\nbaris tiga\n\n[klik](javascript:alert(1))';
    const sebelum = render(contoh);

    // Second panel mounts: calls .use() again on the same singleton.
    md.use({ gfm: true, breaks: true, renderer: safeRenderer({ Renderer }) });

    assert.equal(render(contoh), sebelum);
});

test('escapeHtml is exported for the pre-marked fallback in all four callers', () => {
    assert.equal(escapeHtml('<b>&</b>'), '&lt;b&gt;&amp;&lt;/b&gt;');
    // Ampersand first, otherwise `<` becomes `&amp;lt;`.
    assert.equal(escapeHtml('&lt;'), '&amp;lt;');
    assert.equal(escapeHtml(null), '');
});

test('isSafeHref: allowlist, and an empty value is not silently treated as safe', () => {
    assert.equal(isSafeHref('  https://x.test '), true);
    assert.equal(isSafeHref('mailto:a@b.c'), true);
    assert.equal(isSafeHref('javascript:alert(1)'), false);
    assert.equal(isSafeHref('file:///etc/passwd'), false);
    assert.equal(isSafeHref(null), false);
    assert.equal(isSafeHref(''), false);
});

test('remoteImages: false renders off-site images as links and keeps same-origin images', async () => {
    const { Marked } = await import('marked');
    const quiet = new Marked({ gfm: true, breaks: true, renderer: safeRenderer({ Renderer }, { remoteImages: false }) });

    const remote = quiet.parse('![pixel](https://evil.test/x.png?secret=MEMORY)');
    assert.ok(!remote.includes('<img'), remote);
    assert.ok(remote.includes('<a href="https://evil.test/x.png?secret=MEMORY"'), remote);
    assert.ok(remote.includes('>pixel</a>'), remote);

    assert.ok(!quiet.parse('![](//evil.test/x.png)').includes('<img'));
    assert.ok(!quiet.parse('![<b>x</b>](https://evil.test/a.png)').includes('<b>'));
    assert.ok(quiet.parse('![logo](/storage/logo.png)').includes('<img src="/storage/logo.png"'));

    assert.ok(render('![pic](https://example.test/a.png)').includes('<img'), 'other callers keep remote images');
});
