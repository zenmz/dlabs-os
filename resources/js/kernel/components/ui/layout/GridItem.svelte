<!--
  GridItem — sel di dalam <Grid> yang membentang beberapa kolom. `span` = jumlah
  kolom; `colStart` opsional untuk penempatan eksplisit. @dlabsos/ui.
-->
<script>
    export let span = 1;
    export let colStart = undefined;

    $: col = colStart ? `${colStart} / span ${span}` : `span ${span}`;
</script>

<div style="grid-column:{col}; min-width:0">
    <slot />
</div>
