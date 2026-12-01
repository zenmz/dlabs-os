<!-- StatTile: one metric at a glance: `label`, big `value` + `unit`, optional `caption`; `tone` colors the value (neutral|success|warn|danger|info). Slot `aside` sits right of the value (e.g. Gauge), slot `chart` fills the bottom (e.g. Sparkline), default slot replaces the value line. `plain` drops the tile surface. Adapts to its own width via @container. @dlabsos/ui. -->
<script>
    export let label = '';
    export let value = '';
    export let unit = '';
    export let caption = '';
    export let tone = 'neutral';
    export let plain = false;
    let klass = '';
    export { klass as class };
</script>

<div class="dlabsos-stattile tone-{tone} {klass}" class:is-plain={plain} {...$$restProps}>
    <div class="dlabsos-stattile-main">
        <div class="dlabsos-stattile-text">
            {#if label}<div class="dlabsos-stattile-label">{label}</div>{/if}
            <div class="dlabsos-stattile-value">
                <slot>{value}{#if unit}<span class="dlabsos-stattile-unit">{unit}</span>{/if}</slot>
            </div>
            {#if caption || $$slots.caption}<div class="dlabsos-stattile-caption"><slot name="caption">{caption}</slot></div>{/if}
        </div>
        {#if $$slots.aside}<div class="dlabsos-stattile-aside"><slot name="aside" /></div>{/if}
    </div>
    {#if $$slots.chart}<div class="dlabsos-stattile-chart"><slot name="chart" /></div>{/if}
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-stattile {
        container-type: inline-size;
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-2);
        min-width: 0;
        min-height: 0;
        padding: var(--dlabsos-space-3);
        border-radius: var(--dlabsos-radius-md);
        background: var(--dlabsos-panel-bg);
        border: 1px solid var(--dlabsos-panel-border);
        --stat-color: var(--dlabsos-text);
    }
    .dlabsos-stattile.is-plain { padding: 0; background: none; border: 0; }
    :global(.dlabsos-widget-card) .dlabsos-stattile:not(.is-plain) {
        background: var(--dlabsos-glass-bg);
        border-color: var(--dlabsos-surface-border);
        box-shadow: var(--dlabsos-liquid-shine);
    }
    @media (prefers-reduced-transparency: reduce) {
        :global(.dlabsos-widget-card) .dlabsos-stattile:not(.is-plain) {
            background: var(--dlabsos-panel-bg);
            border-color: var(--dlabsos-panel-border);
            box-shadow: none;
        }
    }
    .tone-success { --stat-color: var(--dlabsos-green); }
    .tone-warn { --stat-color: var(--dlabsos-warn); }
    .tone-danger { --stat-color: var(--dlabsos-danger); }
    .tone-info { --stat-color: var(--dlabsos-blue); }
    .dlabsos-stattile-main { display: flex; align-items: center; gap: var(--dlabsos-space-3); min-width: 0; }
    .dlabsos-stattile-text { flex: 1; min-width: 0; }
    .dlabsos-stattile-label { font-size: var(--dlabsos-fs-xs); font-weight: var(--dlabsos-fw-semibold); letter-spacing: 0.04em; text-transform: uppercase; color: var(--dlabsos-text-muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .dlabsos-stattile-value { font-size: var(--dlabsos-fs-2xl); font-weight: var(--dlabsos-fw-bold); line-height: 1.15; color: color-mix(in srgb, var(--stat-color) 70%, var(--dlabsos-text)); font-variant-numeric: tabular-nums; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .dlabsos-stattile-unit { margin-left: 0.2em; font-size: 0.55em; font-weight: var(--dlabsos-fw-semibold); color: var(--dlabsos-text-muted); }
    .dlabsos-stattile-caption { font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .dlabsos-stattile-aside { flex-shrink: 0; width: clamp(2.75rem, 32cqi, 5.5rem); }
    .dlabsos-stattile-chart { flex: 1; min-height: 0; display: flex; align-items: flex-end; }
    @container (max-width: 11rem) {
        .dlabsos-stattile-value { font-size: var(--dlabsos-fs-lg); }
        .dlabsos-stattile-aside { width: 2.5rem; }
    }
    }
</style>
