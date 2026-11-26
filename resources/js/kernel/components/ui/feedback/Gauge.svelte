<!-- Gauge: radial ring for a scalar against thresholds (same `warnAt`/`dangerAt` semantics as Meter, percent of `max`). Square, sized by its container (or `size`); `value` null = waiting state. Default center shows the rounded percent + `label`; the default slot replaces it. @dlabsos/ui. -->
<script>
    export let value = null;
    export let max = 100;
    export let warnAt = 75;
    export let dangerAt = 90;
    export let label = '';
    export let size = null;
    export let thickness = 9;

    $: R = 50 - thickness / 2;
    $: C = 2 * Math.PI * R;

    $: pct = value === null || value === undefined ? null : Math.min(100, Math.max(0, (value / (max || 1)) * 100));
    $: level = pct === null ? 'idle' : pct >= dangerAt ? 'danger' : pct >= warnAt ? 'warn' : 'ok';
    $: offset = pct === null ? C : C * (1 - pct / 100);
</script>

<div class="dlabsos-gauge is-{level}" style:width={size} role="meter" aria-valuenow={pct === null ? 0 : value} aria-valuetext={pct === null ? '—' : `${Math.round(pct)}%`} aria-valuemin="0" aria-valuemax={max} aria-label={label || undefined}>
    <svg viewBox="0 0 100 100">
        <circle class="dlabsos-gauge-track" cx="50" cy="50" r={R} stroke-width={thickness} />
        <circle class="dlabsos-gauge-arc" cx="50" cy="50" r={R} stroke-width={thickness} stroke-dasharray={C} stroke-dashoffset={offset} transform="rotate(-90 50 50)" />
    </svg>
    <div class="dlabsos-gauge-center">
        <slot {pct} {level}>
            <span class="dlabsos-gauge-value">{#if pct === null}—{:else}{Math.round(pct)}<small>%</small>{/if}</span>
            {#if label}<span class="dlabsos-gauge-label">{label}</span>{/if}
        </slot>
    </div>
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-gauge {
        position: relative;
        aspect-ratio: 1;
        width: 100%;
        max-width: 100%;
        max-height: 100%;
        container-type: inline-size;
        --gauge-color: var(--dlabsos-green);
    }
    .dlabsos-gauge.is-warn { --gauge-color: var(--dlabsos-warn); }
    .dlabsos-gauge.is-danger { --gauge-color: var(--dlabsos-danger); }
    .dlabsos-gauge.is-idle { --gauge-color: var(--dlabsos-status-muted); }
    .dlabsos-gauge svg { display: block; width: 100%; height: 100%; }
    .dlabsos-gauge-track { fill: none; stroke: var(--dlabsos-panel-border); }
    .dlabsos-gauge-arc { fill: none; stroke: var(--gauge-color); stroke-linecap: round; transition: stroke-dashoffset 0.4s ease, stroke 0.2s; }
    .dlabsos-gauge-center { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; text-align: center; line-height: 1.1; }
    .dlabsos-gauge-value { font-size: clamp(0.6rem, 24cqi, 2.25rem); font-weight: var(--dlabsos-fw-bold); color: var(--dlabsos-text); font-variant-numeric: tabular-nums; }
    .dlabsos-gauge-value small { font-size: 0.55em; font-weight: var(--dlabsos-fw-semibold); color: var(--dlabsos-text-muted); }
    .dlabsos-gauge-label { font-size: clamp(0.5rem, 10cqi, 0.8rem); color: var(--dlabsos-text-muted); }
    @container (max-width: 3.5rem) { .dlabsos-gauge-label { display: none; } }
    }
</style>
