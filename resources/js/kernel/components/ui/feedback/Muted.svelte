<!--
  Muted — teks redup sekunder (keterangan, hint inline). Membungkus atom
  .dlabsos-muted (app.css). `as` memilih elemen (span default / p / div).
  Teks via prop `text` atau slot. @dlabsos/ui.
-->
<script>
    export let as = 'span'; // 'span' | 'p' | 'div'
    export let text = '';
    let className = '';
    export { className as class };
</script>

<svelte:element this={as} class="dlabsos-muted {className}" {...$$restProps}>
    {#if text}{text}{:else}<slot />{/if}
</svelte:element>
