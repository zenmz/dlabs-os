<!--
  SectionTitle — label heading kecil uppercase pemisah seksi (pola macOS
  Settings / sidebar group). Membungkus atom .dlabsos-section-title (app.css).
  Teks via prop `text` atau slot. @dlabsos/ui.
-->
<script>
    export let text = '';
    let className = '';
    export { className as class };
</script>

<div class="dlabsos-section-title {className}" {...$$restProps}>
    {#if text}{text}{:else}<slot />{/if}
</div>
