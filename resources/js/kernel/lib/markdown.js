// Markdown yang aman ditanam lewat `{@html}` — SATU kebijakan untuk seluruh
// DLabsOS. Dipakai kartu Catatan project (dproject/OverviewTab), balasan model
// (dchitchat/ChatPanel, widgets/ai-chat), dan pratinjau markdown (dcode/FileViewer).
//
// Ada di kernel/lib/ (bukan di dalam masing-masing komponen) karena dua alasan
// yang keduanya sudah terbukti merugikan, bukan teoretis:
//
// 1. BISA DITES. `marked` tersedia di `node --test`, jadi aturan di sini diuji
//    terhadap parser sungguhan — bukan diyakini benar dari membaca kode. Aturan
//    yang terkubur di dalam `.svelte` tak bisa dites sama sekali (tak ada
//    kompiler Svelte di harness), dan itulah kenapa cacat di bawah bertahan lama.
//
// 2. ⚠️ KEBIJAKANNYA TAK BOLEH BEDA ANTAR PAKET. `marked.use()` memutasi
//    INSTANCE SINGLETON: `import('marked')` memberi modul yang sama ke semua
//    island di satu halaman, jadi konfigurasi panel yang di-mount PALING AKHIR
//    berlaku untuk semuanya. Dulu DProject meng-escape sementara tiga paket lain
//    membuang → membuka DProject lalu DCode membuat catatan project ikut memakai
//    kebijakan "buang", dan teks ketikan user tertelan. Selama tiap paket merakit
//    renderer sendiri, kelas bug itu tak bisa ditutup. Satu helper = satu
//    kebijakan = urutan mount tak lagi berpengaruh.
//
// Dua lapis, dan keduanya perlu:
//   a. HTML mentah tak pernah dieksekusi (`renderer.html`). Tanpa ini satu
//      `<img src=x onerror=…>` sudah cukup untuk menjalankan kode.
//   b. Skema tautan disaring — `renderer.html` TIDAK menjangkau `href`, jadi
//      `[klik](javascript:alert(1))` tetap lolos walau lapis pertama terpasang.
//      Jebakan ini pernah lolos di TIGA paket sekaligus justru karena lapis
//      pertama terpasang dan membuat semuanya terasa sudah aman.
//
// ⚠️ HTML mentah DI-ESCAPE jadi teks harfiah, TAK PERNAH dibuang. `renderer.html
// = () => ''` (pola lama repo ini) bukan menghapus tagnya melainkan MENELAN TEKS:
// marked melahap blok HTML sampai batas blok, jadi `<script>x</script> dan teks`
// kehilangan "dan teks", `baris satu / <div>x</div> / baris tiga` kehilangan
// SELURUH baris tiga, dan README dengan `<div align="center">…</div>` kehilangan
// blok itu tanpa jejak. Menghilangkan isi tulisan orang tanpa bilang apa-apa
// adalah cacat yang berkali-kali ditolak di repo ini (lihat `dropped_filled` pada
// kurva & pelaporan pemotongan di pencarian/linimasa). Berisik tapi jujur lebih
// baik daripada rapi tapi diam-diam hilang.

import { diagramKindOf } from './diagram.js';

/**
 * Skema yang boleh jadi tautan/gambar. Daftar IZIN, bukan daftar larangan:
 * skema aneh yang belum terpikirkan harus gagal tertutup, bukan lolos.
 * Relatif (`/…`) & anchor (`#…`) ikut karena keduanya tak bisa mengeksekusi apa pun.
 */
export const isSafeHref = (href) => /^(https?:|mailto:|#|\/)/i.test(String(href ?? '').trim());

/**
 * Escape minimal untuk teks yang ditanam ke HTML. Diekspor karena keempat
 * pemanggil butuh fallback yang sama persis selama `marked` (lazy-load) belum
 * siap — sebelumnya disalin identik di tiap komponen.
 * Sepadan dgn `plugins/dproject/lib/report/esc.js`, yang sengaja dibiarkan
 * terpisah: itu milik jalur cetak dan tak boleh ikut berubah kalau yang ini berubah.
 */
export const escapeHtml = (text) =>
    String(text ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

// Tetap terbaca sebagai blok kode bila pemanggil tak memanggil `hydrateDiagrams`; encode URI menjauhkan `"`, `<`, `&` dari atribut.
export function diagramPlaceholder(kind, text) {
    if (diagramKindOf(kind) !== kind) throw new TypeError(`Unknown diagram kind: ${kind}`);
    const code = String(text ?? '').replace(/\n$/, '');
    return `<div class="dlabsos-diagram-source" data-dlabsos-diagram="${kind}" data-source="${encodeURIComponent(code)}">`
        + `<pre><code class="language-${kind}">${escapeHtml(code)}\n</code></pre></div>\n`;
}

/**
 * Renderer marked yang menjinakkan HTML mentah (jadi teks harfiah) dan tautan
 * berskema aneh. Tanpa opsi — kebijakannya tunggal, lihat catatan singleton di atas.
 *
 * `link`/`image` MENDELEGASIKAN ke renderer bawaan untuk href yang lolos — bukan
 * merakit string `<a>`/`<img>` sendiri. Dengan begitu escaping milik marked yang
 * tetap bekerja (href berisi kutip jadi `%22`); merakit sendiri berarti menulis
 * ulang escaping dan membuka lubang baru sambil menutup yang lama.
 *
 * Yang tak lolos turun jadi TEKS BIASA, bukan dihapus: kalimatnya tetap utuh,
 * tautannya saja yang mati.
 *
 * @param {object} marked modul `marked` hasil `import('marked')` (butuh `Renderer`)
 */
export function safeRenderer(marked) {
    const base = new marked.Renderer();
    const renderer = new marked.Renderer();

    // `token.raw` (bukan `token.text`): untuk blok, raw memuat SELURUH potongan
    // yang dilahap marked — itulah yang harus tetap terlihat.
    renderer.html = (token) => escapeHtml(token?.raw ?? token?.text ?? '');

    renderer.link = function (token) {
        return isSafeHref(token?.href)
            ? base.link.call(this, token)
            : this.parser.parseInline(token?.tokens ?? []);
    };

    renderer.image = function (token) {
        return isSafeHref(token?.href) ? base.image.call(this, token) : (token?.text ?? '');
    };

    renderer.code = function (token) {
        const kind = diagramKindOf(token?.lang);
        if (!kind) return base.code.call(this, token);
        try {
            return diagramPlaceholder(kind, token?.text);
        } catch {
            // encodeURIComponent melempar pada surrogate tunggal; blok kode biasa lebih baik daripada render yang gagal.
            return base.code.call(this, token);
        }
    };

    return renderer;
}
