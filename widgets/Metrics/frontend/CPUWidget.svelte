<script>
    import { onMount } from 'svelte';
    import { metrics } from './metricsStore.js';
    import { statusFor } from './metricsFormat.js';
    import WidgetCard from './WidgetCard.svelte';

    export let ctx;

    const t = ctx.t;

    // pluginSlug must match the kind:'window' surface id in main.js
    const DETAIL_WINDOW = { pluginSlug: 'system-monitor', title: 'System Monitor', width: 460, height: 680 };

    const RADIUS = 26;
    const CIRCUMFERENCE = 2 * Math.PI * RADIUS;

    $: cpu = $metrics.cpu;
    $: status = statusFor(cpu);
    $: gaugeOffset = cpu === null ? CIRCUMFERENCE : CIRCUMFERENCE * (1 - Math.min(cpu, 100) / 100);
    $: gaugeAngle = cpu === null ? -90 : -90 + (Math.min(cpu, 100) / 100) * 360;
    $: gaugeDotX = 32 + RADIUS * Math.cos((gaugeAngle * Math.PI) / 180);
    $: gaugeDotY = 32 + RADIUS * Math.sin((gaugeAngle * Math.PI) / 180);

    function openDetail() {
        ctx.openWindow(DETAIL_WINDOW);
    }

    onMount(() => metrics.start());
</script>

<WidgetCard onClick={openDetail} sourceId="system-monitor">
    <div class="wm-top">
        <div class="wm-info">
            <h3 class="wm-title">Processor</h3>
            <p class="wm-subtitle">{$metrics.model ?? $t('metrics.detectingCpu')}</p>
        </div>

        <div class="wm-side">
            <div class="wm-status">
                <span class="wm-status-dot" class:is-online={$metrics.online} style:background={status.color}></span>
                <span class="wm-status-label" style:--status-color={status.color}>{$t(status.labelKey)}</span>
            </div>

            <div class="wm-gauge">
                <svg viewBox="0 0 64 64" width="100%" height="100%">
                    <circle cx="32" cy="32" r={RADIUS} fill="none" stroke="rgb(100 116 139 / 0.18)" stroke-width="6" />
                    <circle
                        cx="32" cy="32" r={RADIUS} fill="none" stroke="url(#wm-gauge-gradient)" stroke-width="6"
                        stroke-linecap="round"
                        stroke-dasharray={CIRCUMFERENCE}
                        stroke-dashoffset={gaugeOffset}
                        transform="rotate(-90 32 32)"
                    />
                    {#if cpu !== null}
                        <circle cx={gaugeDotX} cy={gaugeDotY} r="2.5" fill="#fff" />
                    {/if}
                    <defs>
                        <linearGradient id="wm-gauge-gradient" x1="0%" y1="0%" x2="100%" y2="100%">
                            <stop offset="0%" style="stop-color: var(--dlabsos-blue)" />
                            <stop offset="100%" style="stop-color: var(--dlabsos-green)" />
                        </linearGradient>
                    </defs>
                </svg>
                <div class="wm-gauge-center">
                    <span class="wm-gauge-value">{cpu !== null ? cpu.toFixed(0) : '—'}%</span>
                </div>
            </div>
        </div>
    </div>
</WidgetCard>

<style>
    .wm-top {
        display: flex;
        /* .wm-top fills the card so .wm-side has a definite height reference; min-height:0 lets it shrink */
        align-items: flex-start;
        gap: 0.5rem;
        flex: 1;
        min-height: 0;
    }

    .wm-info {
        flex: 1;
        min-width: 0;
    }

    .wm-side {
        /* grows with .wm-top but is capped so the gauge does not balloon on tall cards */
        display: flex;
        align-items: center;
        gap: 0.6rem;
        flex-shrink: 0;
        height: 100%;
        max-height: 6rem;
        min-height: 2rem;
    }

    .wm-title {
        margin: 0;
        font-size: 1.05rem;
        font-weight: 700;
        color: var(--dlabsos-text);
        line-height: 1.2;
    }

    .wm-subtitle {
        margin: 0.15rem 0 0;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted);
    }

    .wm-status {
        display: flex;
        align-items: center;
        gap: 0.4rem;
        flex-shrink: 0;
    }

    .wm-status-dot {
        width: 0.5rem;
        height: 0.5rem;
        border-radius: 50%;
        flex-shrink: 0;
        opacity: 0.5;
    }

    .wm-status-dot.is-online {
        opacity: 1;
    }

    .wm-status-label {
        font-size: 0.75rem;
        font-weight: 600;
        /* mix toward the text token so the label stays readable on both themes */
        color: color-mix(in srgb, var(--status-color) 60%, var(--dlabsos-text) 40%);
    }

    .wm-gauge {
        position: relative;
        /* width derives from the final height, keeping the gauge round */
        height: 100%;
        width: auto;
        aspect-ratio: 1;
        flex-shrink: 0;
        /* font sizes track the gauge via container units */
        container-type: size;
    }

    .wm-gauge-center {
        position: absolute;
        inset: 0;
        display: flex;
        align-items: center;
        justify-content: center;
    }

    .wm-gauge-value {
        font-size: clamp(0.6rem, 24cqh, 0.95rem);
        font-weight: 700;
        color: var(--dlabsos-text);
    }

</style>
