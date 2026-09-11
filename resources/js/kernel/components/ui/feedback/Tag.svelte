<!--
  Tag — pill/label netral kecil (radius penuh, mis. "backend", "php-8.3").
  Beda dari <Badge> (uppercase kotak) dan <Chip> (interaktif/removable).
  Membungkus atom .dlabsos-tag (app.css). Teks via prop `text` atau slot;
  slot `icon` di depan. @dlabsos/ui.
-->
<script>
    export let text = '';
    let className = '';
    export { className as class };
</script>

<span class="dlabsos-tag {className}" {...$$restProps}>
    <slot name="icon" />{#if text}{text}{:else}<slot />{/if}
</span>
