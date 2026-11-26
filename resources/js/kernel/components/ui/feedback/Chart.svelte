<!-- Chart: reusable line/area/bar/donut chart on apexcharts. Colors/text/grid come from --dlabsos-* tokens via getComputedStyle and re-render on theme change (MutationObserver on body[data-theme]). `series`: [{name,data}] for line/area/bar; number[] + `labels` for donut. `timeSeries` = datetime x-axis (data [[ms, y]]); `live` drops animations for per-tick feeds. When only `series` changes the chart takes the cheap updateSeries path; that needs `options` to be a stable object (an inline `options={{…}}` literal rebuilds on every update). `fill` from options replaces the default instead of merging. @dlabsos/ui. -->
<script>
    import { onMount, onDestroy } from 'svelte';

    export let type = 'line'; // line | area | bar | donut
    export let series = [];
    export let categories = [];
    export let labels = [];
    export let height = 240;
    export let options = {};
    export let timeSeries = false;
    export let live = false;

    let el;
    let chart;
    let ready = false;
    let observer;
    let applied = null;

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
        return deepMerge({
            chart: { type, height, toolbar: { show: false }, fontFamily: 'inherit', background: 'transparent', animations: { enabled: !live } },
            series,
            labels: type === 'donut' ? labels : [],
            colors: palette,
            stroke: { curve: 'smooth', width: type === 'bar' ? 0 : 2 },
            fill: type === 'area' ? { type: 'gradient', gradient: { opacityFrom: 0.35, opacityTo: 0.05 } } : {},
            dataLabels: { enabled: false },
            grid: { borderColor: grid, strokeDashArray: 4 },
            xaxis: {
                ...(timeSeries ? { type: 'datetime' } : { categories }),
                labels: { style: { colors: text }, ...(timeSeries ? { datetimeUTC: false } : {}) },
                axisBorder: { color: grid },
                axisTicks: { color: grid },
            },
            yaxis: { labels: { style: { colors: text } } },
            legend: { labels: { colors: text } },
            tooltip: { theme: dark ? 'dark' : 'light', ...(timeSeries ? { x: { format: 'dd MMM HH:mm:ss' } } : {}) },
        }, options, ['fill']);
    }

    // caller options are merged into the defaults object by object, so overriding e.g. yaxis.min keeps the token label colors; arrays, functions and `replaceKeys` (fill: a solid opacity array must not inherit the area gradient) replace
    function deepMerge(base, over, replaceKeys = []) {
        if (!isPlain(base) || !isPlain(over)) return over === undefined ? base : over;
        const out = { ...base };
        for (const [k, v] of Object.entries(over)) out[k] = replaceKeys.includes(k) ? v : deepMerge(base[k], v);
        return out;
    }

    function isPlain(v) {
        return v !== null && typeof v === 'object' && !Array.isArray(v);
    }

    onMount(async () => {
        const mod = await import('apexcharts');
        const initial = shape();
        chart = new mod.default(el, build());
        await chart.render();
        applied = initial;
        ready = true;
        observer = new MutationObserver(() => chart?.updateOptions(build(), false, true));
        observer.observe(document.body, { attributes: true, attributeFilter: ['data-theme'] });
    });
    onDestroy(() => {
        observer?.disconnect();
        chart?.destroy();
    });

    // everything except `series`; when this is unchanged a tick only needs updateSeries, not a full option rebuild
    function shape() {
        return { type, height, options, categories, labels, timeSeries, live };
    }

    function sync() {
        const next = shape();
        const sameShape = applied && Object.keys(next).every((k) => next[k] === applied[k]);
        if (sameShape) {
            chart.updateSeries(series, !live);
            return;
        }
        applied = next;
        chart.updateOptions(build(), false, !live);
    }

    // Each prop must be referenced explicitly: Svelte only tracks identifiers written directly in the reactive statement, not those used inside build().
    $: if (chart && ready) { series; categories; labels; type; height; options; timeSeries; live; sync(); }
</script>

<div class="dlabsos-chart" bind:this={el}></div>

<style>
    @layer dlabsos.components {
    /* Chart: apexcharts wrapper (colors read from tokens via getComputedStyle). */
    .dlabsos-chart { width: 100%; }
    }
</style>
