<script>
    import { onMount } from 'svelte';
    import HardDrive from '@lucide/svelte/icons/hard-drive';
    import { metrics } from './metricsStore.js';
    import { formatGB } from './metricsFormat.js';
    import WidgetCard from './WidgetCard.svelte';
    import { ProgressBar, Button } from '@dlabsos/ui';

    $: disk = $metrics.disk;
    $: pct = disk?.pct ?? null;
    $: availableGB = disk ? formatGB(disk.total - disk.used) : '—';
    $: usedGB = disk ? formatGB(disk.used) : '—';
    $: totalGB = disk ? formatGB(disk.total) : '—';

    onMount(() => metrics.start());
</script>

<WidgetCard>
    <div class="sw-top">
        <div class="sw-info">
            <div class="sw-headline">{availableGB} <span class="sw-unit">GB</span></div>
            <p class="sw-subtitle">Available Storage</p>
        </div>
        <span class="sw-icon" aria-hidden="true"><HardDrive size={22} strokeWidth={1.75} /></span>
    </div>

    <div class="sw-bar-wrap">
        <ProgressBar value={pct !== null ? Math.min(pct, 100) : 0} />
    </div>
    <p class="sw-used">{usedGB} GB Used</p>

    <div class="sw-footer">
        <span class="sw-footer-label">Local Disk · {totalGB} GB</span>
        <Button type="button" variant="secondary" size="sm" title="Segera hadir" disabled>Release</Button>
    </div>
</WidgetCard>

<style>
    .sw-top {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
    }

    .sw-headline {
        font-size: 1.6rem;
        font-weight: 700;
        color: var(--dlabsos-text);
        line-height: 1.1;
    }

    .sw-unit {
        font-size: 0.85rem;
        font-weight: 600;
        color: var(--dlabsos-text-muted);
    }

    .sw-subtitle {
        margin: 0.15rem 0 0;
        font-size: 0.78rem;
        color: var(--dlabsos-text-muted);
    }

    .sw-icon {
        display: flex;
        color: var(--dlabsos-text);
        opacity: 0.6;
        flex-shrink: 0;
    }

    .sw-bar-wrap {
        margin-top: 1rem;
    }

    /* Gradient biru→hijau khas dlabs, sama seperti Processor. */
    .sw-bar-wrap :global(.dlabsos-progress-fill) {
        background: linear-gradient(90deg, var(--dlabsos-blue), var(--dlabsos-green));
    }

    .sw-used {
        margin: 0.45rem 0 0;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted);
    }

    .sw-footer {
        display: flex;
        align-items: center;
        justify-content: space-between;
        /* auto: menyerap SISA ruang vertikal WidgetCard (flex column, height:100%)
           dan mengempis sampai 0 kalau ruang sempit — footer menempel ke tepi
           bawah kartu TANPA overflow, jarak ke konten di atasnya yang adaptif. */
        margin-top: auto;
    }

    .sw-footer-label {
        font-size: 0.72rem;
        font-weight: 600;
        color: var(--dlabsos-text-muted);
    }

</style>
