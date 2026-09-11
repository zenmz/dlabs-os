<!--
  StatusDot — titik indikator semantik. Membungkus atom .dlabsos-status-dot*
  (app.css). `state`: success/running/warn/danger/stopped/info/neutral;
  `size='sm'` mengecilkan; `pulse` menambah animasi. @dlabsos/ui.
-->
<script>
    export let state = 'neutral'; // success|running|warn|danger|stopped|info|neutral
    export let size = null; // null | 'sm'
    export let pulse = false;
</script>

<span
    class="dlabsos-status-dot is-{state}"
    class:dlabsos-status-dot-sm={size === 'sm'}
    class:is-pulse={pulse}
></span>
