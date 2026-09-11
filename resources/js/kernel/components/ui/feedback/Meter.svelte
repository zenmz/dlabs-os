<!--
  Meter — indikator skalar dalam rentang dengan ambang warna (HTML <meter>). Beda
  dari ProgressBar (yang menunjukkan progres tugas): Meter menunjukkan nilai statis
  vs ambang (mis. penggunaan disk). Membungkus atom .dlabsos-meter*. Warna: hijau
  default, kuning ≥ `warnAt`, merah ≥ `dangerAt` (persen dari max). @dlabsos/ui.
-->
<script>
    export let value = 0;
    export let min = 0;
    export let max = 100;
    export let warnAt = 70;
    export let dangerAt = 90;

    $: pct = Math.min(100, Math.max(0, ((value - min) / (max - min)) * 100));
    $: level = pct >= dangerAt ? 'danger' : pct >= warnAt ? 'warn' : 'ok';
</script>

<div class="dlabsos-meter" role="meter" aria-valuenow={value} aria-valuemin={min} aria-valuemax={max}>
    <div class="dlabsos-meter-fill" class:is-warn={level === 'warn'} class:is-danger={level === 'danger'} style="width:{pct}%"></div>
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-meter {
        width: 100%;
        height: 0.5rem;
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-panel-border);
        overflow: hidden;
    }
    .dlabsos-meter-fill { height: 100%; border-radius: inherit; background: var(--dlabsos-green); transition: width 0.2s; }
    .dlabsos-meter-fill.is-warn { background: var(--dlabsos-warn); }
    .dlabsos-meter-fill.is-danger { background: var(--dlabsos-danger); }
    }
</style>
