<!--
  Content — area konten utama di dalam <Split> (flex:1, scroll-y, padding).
  Membungkus atom .dlabsos-content (app.css). Teruskan `class` konsumen untuk
  override padding/layout. `flush` = tanpa padding & tanpa scroll sendiri: anak
  (mis. <Stack fill scroll>) mengatur tinggi dan scroll-nya. @dlabsos/ui.
-->
<script>
    let className = '';
    export { className as class };
    export let flush = false;
</script>

<div class="dlabsos-content {className}" class:is-flush={flush} {...$$restProps}><slot /></div>
