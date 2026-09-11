<!--
  Content — area konten utama di dalam <Split> (flex:1, scroll-y, padding).
  Membungkus atom .dlabsos-content (app.css). Teruskan `class` konsumen untuk
  override padding/layout. @dlabsos/ui.
-->
<script>
    let className = '';
    export { className as class };
</script>

<div class="dlabsos-content {className}" {...$$restProps}><slot /></div>
