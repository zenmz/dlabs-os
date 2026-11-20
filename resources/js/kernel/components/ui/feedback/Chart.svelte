<!-- Chart: reusable line/area/bar/donut chart on apexcharts. Colors/text/grid come from --dlabsos-* tokens via getComputedStyle and re-render on theme change (MutationObserver on body[data-theme]). `series`: [{name,data}] for line/area/bar; number[] + `labels` for donut. @dlabsos/ui. -->
<script>
    import { onMount, onDestroy } from 'svelte';

    export let type = 'line'; // line | area | bar | donut
    export let series = [];
    export let categories = [];
    export let labels = [];
    export let height = 240;
    export let options = {};

    let el;
    let chart;
    let ready = false;
    let observer;

    const cssVar = (name, fallback) => getComputedStyle(document.body).getPropertyValue(name).trim() || fallback;

    function build() {
        const text = cssVar('--dlabsos-text-muted', '#64748b');
        const grid = cssVar('--dlabsos-divider', 'rgba(0,0,0,0.1)');
        const palette = [
            cssVar('--dlabsos-blue', '#2088c3'),
            cssVar('--dlabsos-green', '#5cd313'),
            cssVar('--dlabsos-warn', '#f59e0b'),
            cssVar('--dlabsos-danger', '#dc2626'),
        ];
        const dark = document.body.dataset.theme === 'dark';
        // `grid` is deep-merged (not part of the `...restOptions` spread) so callers can add grid options (e.g. xaxis.lines.show) without losing the default borderColor/strokeDashArray.
        const { grid: gridOverride, ...restOptions } = options;
        return {
            chart: { type, height, toolbar: { show: false }, fontFamily: 'inherit', background: 'transparent' },
            series,
            labels: type === 'donut' ? labels : [],
            colors: palette,
            stroke: { curve: 'smooth', width: type === 'bar' ? 0 : 2 },
            fill: type === 'area' ? { type: 'gradient', gradient: { opacityFrom: 0.35, opacityTo: 0.05 } } : {},
            dataLabels: { enabled: false },
            grid: { borderColor: grid, strokeDashArray: 4, ...gridOverride },
            xaxis: { categories, labels: { style: { colors: text } }, axisBorder: { color: grid }, axisTicks: { color: grid } },
            yaxis: { labels: { style: { colors: text } } },
            legend: { labels: { colors: text } },
            tooltip: { theme: dark ? 'dark' : 'light' },
            ...restOptions,
        };
    }

    onMount(async () => {
        const mod = await import('apexcharts');
        chart = new mod.default(el, build());
        await chart.render();
        ready = true;
        observer = new MutationObserver(() => chart?.updateOptions(build(), false, true));
        observer.observe(document.body, { attributes: true, attributeFilter: ['data-theme'] });
    });
    onDestroy(() => {
        observer?.disconnect();
        chart?.destroy();
    });

    // Update on data/props change. Each prop must be referenced explicitly: Svelte only tracks identifiers written directly in the reactive statement, not those used inside build(), so `series` changes (e.g. per-tick live updates) would never re-render.
    $: if (chart && ready) { series; categories; labels; type; height; options; chart.updateOptions(build(), false, true); }
</script>

<div class="dlabsos-chart" bind:this={el}></div>

<style>
    @layer dlabsos.components {
    /* Chart: apexcharts wrapper (colors read from tokens via getComputedStyle). */
    .dlabsos-chart { width: 100%; }
    }
</style>
