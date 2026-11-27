<script>
    import { onMount } from 'svelte';
    import { WidgetCard, StatTile, Sparkline, Meter, Gauge, StatusDot } from '@dlabsos/ui';
    import { metrics } from './metricsStore.js';
    import { statusFor, splitBytes, splitRate, formatBytes, formatRate, formatPct, WARN_PCT, HIGH_PCT } from './metricsFormat.js';
    import { DETAIL_WINDOW } from './surfaces.js';

    export let ctx;

    const t = ctx.t;

    $: m = $metrics;
    $: cpuStatus = statusFor(m.cpu);
    $: ramStatus = statusFor(m.ram?.pct);
    $: diskStatus = statusFor(m.disk?.pct);
    $: ramUsed = splitBytes(m.ram?.used);
    $: diskUsed = splitBytes(m.disk?.used);
    $: rx = splitRate(m.net?.rx_bps);

    function openDetail() {
        ctx.openWindow({ ...DETAIL_WINDOW, title: $t('metrics.monitorTitle') });
    }

    onMount(() => metrics.start());
</script>

<WidgetCard onClick={openDetail} sourceId={DETAIL_WINDOW.pluginSlug} label={$t('metrics.openMonitor')}>
    <div class="ov">
        <div class="ov-head">
            <span class="ov-title">{$t('metrics.title')}</span>
            <span class="ov-live">
                <StatusDot state={m.online ? 'success' : 'neutral'} size="sm" pulse={m.online} />
                {m.online ? $t('metrics.live') : $t('metrics.offline')}
            </span>
        </div>

        <div class="ov-grid">
            <StatTile label="CPU" value={formatPct(m.cpu)} unit="%" tone={cpuStatus.tone} caption={$t(cpuStatus.labelKey)}>
                <div class="ov-ring" slot="aside"><Gauge value={m.cpu} warnAt={WARN_PCT} dangerAt={HIGH_PCT} thickness={8} /></div>
                <div class="ov-chart" slot="chart"><Sparkline data={m.trend.cpu} min={0} max={100} tone={cpuStatus.tone === 'success' ? 'info' : cpuStatus.tone} height="100%" /></div>
            </StatTile>

            <StatTile label={$t('metrics.memory')} value={ramUsed.value} unit={ramUsed.unit} tone={ramStatus.tone} caption={m.ram ? $t('metrics.ofTotal', { total: formatBytes(m.ram.total), pct: formatPct(m.ram.pct) }) : $t('metrics.status.waiting')}>
                <div class="ov-ring" slot="aside"><Gauge value={m.ram?.pct ?? null} warnAt={WARN_PCT} dangerAt={HIGH_PCT} thickness={8} /></div>
                <div class="ov-chart" slot="chart"><Sparkline data={m.trend.ram} min={0} max={100} tone="accent" height="100%" /></div>
            </StatTile>

            <StatTile label={$t('metrics.storage')} value={diskUsed.value} unit={diskUsed.unit} tone={diskStatus.tone} caption={m.disk ? $t('metrics.free', { free: formatBytes(m.disk.total - m.disk.used) }) : $t('metrics.status.waiting')}>
                <div class="ov-ring" slot="aside"><Gauge value={m.disk?.pct ?? null} warnAt={WARN_PCT} dangerAt={HIGH_PCT} thickness={8} /></div>
                <div class="ov-meter" slot="chart"><Meter value={m.disk?.pct ?? 0} warnAt={WARN_PCT} dangerAt={HIGH_PCT} /></div>
            </StatTile>

            <StatTile label={$t('metrics.network')} caption={`↑ ${formatRate(m.net?.tx_bps)}`}>
                ↓ {rx.value}<span class="ov-unit">{rx.unit}</span>
                <div class="ov-chart" slot="chart"><Sparkline series={[{ data: m.trend.rx, tone: 'info' }, { data: m.trend.tx, tone: 'accent' }]} min={0} height="100%" /></div>
            </StatTile>
        </div>

        <div class="ov-list">
            <StatTile plain label="CPU" value={formatPct(m.cpu)} unit="%" tone={cpuStatus.tone} />
            <StatTile plain label={$t('metrics.memory')} value={formatPct(m.ram?.pct)} unit="%" tone={ramStatus.tone} />
            <StatTile plain label={$t('metrics.storage')} value={formatPct(m.disk?.pct)} unit="%" tone={diskStatus.tone} />
            <StatTile plain label={$t('metrics.network')} value={`↓ ${rx.value}`} unit={rx.unit} />
        </div>
    </div>
</WidgetCard>

<style>
    /* layout only: tile content and colors come from @dlabsos/ui */
    .ov {
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-3);
        height: 100%;
        min-height: 0;
    }

    .ov-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--dlabsos-space-2);
    }

    .ov-title {
        font-size: var(--dlabsos-fs-md);
        font-weight: var(--dlabsos-fw-bold);
        color: var(--dlabsos-text);
    }

    .ov-live {
        display: inline-flex;
        align-items: center;
        gap: var(--dlabsos-space-1);
        font-size: var(--dlabsos-fs-xs);
        color: var(--dlabsos-text-muted);
    }

    .ov-grid {
        flex: 1;
        min-height: 0;
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        grid-auto-rows: minmax(0, 1fr);
        gap: var(--dlabsos-space-2);
    }

    .ov-meter {
        width: 100%;
    }

    /* the sparkline takes whatever height the tile has left, down to nothing on short cards */
    .ov-chart {
        width: 100%;
        height: 100%;
        min-height: 0;
        max-height: 4rem;
    }

    .ov-unit {
        margin-left: 0.2em;
        font-size: 0.55em;
        color: var(--dlabsos-text-muted);
    }

    .ov-list {
        display: none;
    }

    /* the WidgetCard is a size container: a narrow card swaps the tiles for a compact list (mockup "rail sempit") */
    @container (max-width: 17rem) {
        .ov-grid {
            display: none;
        }

        .ov-list {
            flex: 1;
            min-height: 0;
            display: grid;
            grid-auto-rows: minmax(0, 1fr);
            align-items: center;
            gap: var(--dlabsos-space-1);
        }
    }

    /* rings only exist on short cards; hiding the aside column too keeps full tiles from reserving room for them */
    .ov-grid :global(.dlabsos-stattile-aside) {
        display: none;
    }

    .ov-ring {
        width: 2.75rem;
        height: 2.75rem;
    }

    /* a short card keeps the four tiles but trades the bottom charts for a percent ring beside the detail text */
    @container (max-height: 13rem) {
        .ov-grid :global(.dlabsos-stattile) {
            padding: 0.35rem var(--dlabsos-space-3);
            justify-content: center;
        }

        .ov-grid :global(.dlabsos-stattile-chart) {
            display: none;
        }

        .ov-grid :global(.dlabsos-stattile-label),
        .ov-grid :global(.dlabsos-stattile-caption) {
            font-size: var(--dlabsos-fs-xs);
            line-height: 1.25;
        }

        .ov-grid :global(.dlabsos-stattile-value) {
            font-size: var(--dlabsos-fs-lg);
            line-height: 1.2;
        }

        .ov-grid :global(.dlabsos-stattile-aside) {
            display: block;
            width: 2.75rem;
        }
    }
</style>
