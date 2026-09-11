<!--
  Toolbar — baris aksi (start | spacer | end). Membungkus atom .dlabsos-toolbar
  (app.css). Slot default = kiri; slot `end` = kanan (didorong spacer). @dlabsos/ui.
-->
<script>
    // Tanpa prop; komposisi murni via slot.
</script>

<div class="dlabsos-toolbar">
    <slot />
    {#if $$slots.end}
        <span class="dlabsos-toolbar-spacer"></span>
        <slot name="end" />
    {/if}
</div>
