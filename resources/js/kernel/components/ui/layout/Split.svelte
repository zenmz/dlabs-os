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
    export let fill = false;
</script>

<div class="dlabsos-split {className}" style={fill ? 'flex:1 1 0; min-height:0; min-width:0; height:auto;' : null} {...$$restProps}><slot /></div>
