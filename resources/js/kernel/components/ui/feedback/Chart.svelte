<!--
  Chart — grafik reusable (line/area/bar/donut) di atas apexcharts (sudah dependency,
  dipakai widget metrics). Warna/teks/grid diambil dari token --dlabsos-* lewat
  getComputedStyle, dan re-render otomatis saat tema desktop berganti (MutationObserver
  di body[data-theme]) — jadi self-contained tanpa import kernel. `series`: untuk
  line/area/bar = [{name,data}]; untuk donut = number[] + `labels`. @dlabsos/ui.
-->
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
        // `grid` di-deep-merge (bukan ikut spread `...restOptions` di bawah) supaya
        // caller bisa menambah opsi grid (mis. xaxis.lines.show) tanpa kehilangan
        // borderColor/strokeDashArray default.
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

    // Update saat data/props berubah. Referensi eksplisit ke tiap prop di sini
    // WAJIB — Svelte hanya melacak identifier yang tertulis langsung di statement
    // reaktif, bukan yang dipakai di dalam body build(), jadi tanpa baris ini
    // perubahan `series` (mis. live update per-tick) tidak pernah memicu re-render.
    $: if (chart && ready) { series; categories; labels; type; height; options; chart.updateOptions(build(), false, true); }
</script>

<div class="dlabsos-chart" bind:this={el}></div>

<style>
    @layer dlabsos.components {
    /* Chart — wrapper apexcharts (warna diambil dari token via getComputedStyle). */
    .dlabsos-chart { width: 100%; }
    }
</style>
