<!--
  Meter — indikator skalar dalam rentang dengan ambang warna (HTML <meter>). Beda
  dari ProgressBar (yang menunjukkan progres tugas): Meter menunjukkan nilai statis
  vs ambang (mis. penggunaan disk). Membungkus atom .dlabsos-meter*. Warna: hijau
  default, kuning ≥ `warnAt`, merah ≥ `dangerAt` (persen dari max).

  `segments` = [{value, tone, label}] menggambar bar bertumpuk (komposisi, mis.
  sah/reviu/draf); `tone`: success | warn | danger | info | neutral. Saat diisi,
  `value`/ambang diabaikan dan total = `max` atau jumlah segmen. @dlabsos/ui.
-->
<script>
    export let value = 0;
    export let min = 0;
    export let max = 100;
    export let warnAt = 70;
    export let dangerAt = 90;
    export let segments = null;

    $: pct = Math.min(100, Math.max(0, ((value - min) / (max - min)) * 100));
    $: level = pct >= dangerAt ? 'danger' : pct >= warnAt ? 'warn' : 'ok';
    $: segTotal = segments ? Math.max(segments.reduce((n, s) => n + Math.max(0, s.value), 0), segments ? max : 0) : 0;
</script>

{#if segments}
    <div class="dlabsos-meter is-stacked" role="img" aria-label={segments.map((s) => `${s.label ?? ''} ${s.value}`).join(', ')}>
        {#each segments as s}
            {#if s.value > 0}
                <div class="dlabsos-meter-seg tone-{s.tone ?? 'neutral'}" style="width:{(s.value / segTotal) * 100}%" title={s.label ? `${s.label}: ${s.value}` : undefined}></div>
            {/if}
        {/each}
    </div>
{:else}
    <div class="dlabsos-meter" role="meter" aria-valuenow={value} aria-valuemin={min} aria-valuemax={max}>
        <div class="dlabsos-meter-fill" class:is-warn={level === 'warn'} class:is-danger={level === 'danger'} style="width:{pct}%"></div>
    </div>
{/if}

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
    .dlabsos-meter.is-stacked { display: flex; gap: 1px; }
    .dlabsos-meter-seg { height: 100%; transition: width 0.2s; }
    .tone-success { background: var(--dlabsos-green); }
    .tone-warn { background: var(--dlabsos-warn); }
    .tone-danger { background: var(--dlabsos-danger); }
    .tone-info { background: var(--dlabsos-blue); }
    .tone-neutral { background: var(--dlabsos-text-muted); opacity: 0.45; }
    }
</style>
