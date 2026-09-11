<!--
  Split — layout dua-kolom (sidebar + konten) mengisi tinggi window. Membungkus
  atom .dlabsos-split (app.css). Isi = <Sidebar> + <Content> (atau markup bebas).
  Teruskan `class` konsumen untuk hook layout tambahan.

  Status bar bukan urusan komponen ini: diisi lewat `ctx.window.setStatus()` dan
  dirender sebagai footer chrome window (kernel), bukan overlay di dalam Split.
  @dlabsos/ui.
-->
<script>
    let className = '';
    export { className as class };
</script>

<div class="dlabsos-split {className}" {...$$restProps}><slot /></div>
