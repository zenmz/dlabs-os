<!-- Sparkline: lightweight SVG trend line (no chart library) that fills its container width. `data` = number[] (null breaks the line) or `series` = [{data, tone}] for several lines; `min`/`max` null = auto-scale; `tone` success|warn|danger|info|accent|neutral; `area` fills under the first line. @dlabsos/ui. -->
<script>
    export let data = [];
    export let series = null;
    export let min = null;
    export let max = null;
    export let tone = 'info';
    export let area = true;
    export let height = '2rem';
    export let label = '';

    const W = 100;
    const H = 32;

    $: lines = (series ?? [{ data, tone }]).map((s) => ({ tone: s.tone ?? tone, values: (s.data ?? []).map((v) => (Number.isFinite(Number(v)) && v !== null ? Number(v) : null)) }));
    $: all = lines.flatMap((l) => l.values).filter((v) => v !== null);
    $: lo = min ?? (all.length ? Math.min(...all) : 0);
    $: hi = max ?? (all.length ? Math.max(...all) : 1);
    $: span = hi - lo || 1;
    $: paths = lines.map((l) => ({ tone: l.tone, ...pathsFor(l.values, lo, span) }));

    function pathsFor(values, lo, span) {
        const n = values.length;
        if (n < 2) return { line: '', fill: '' };
        const x = (i) => ((i * W) / (n - 1)).toFixed(2);
        const y = (v) => (H - ((Math.min(Math.max(v, lo), lo + span) - lo) / span) * (H - 2) - 1).toFixed(2);
        let line = '';
        let fill = '';
        let runStart = null;
        let lastX = null;
        values.forEach((v, i) => {
            if (v === null) {
                if (runStart !== null) fill += `L${lastX} ${H} L${runStart} ${H} Z `;
                runStart = null;
                return;
            }
            const px = x(i);
            const cmd = runStart === null ? 'M' : 'L';
            line += `${cmd}${px} ${y(v)} `;
            fill += `${cmd}${px} ${y(v)} `;
            if (runStart === null) runStart = px;
            lastX = px;
        });
        if (runStart !== null) fill += `L${lastX} ${H} L${runStart} ${H} Z`;
        return { line: line.trim(), fill: fill.trim() };
    }
</script>

<svg class="dlabsos-sparkline" style:height viewBox="0 0 {W} {H}" preserveAspectRatio="none" role="img" aria-label={label || undefined} aria-hidden={label ? undefined : 'true'}>
    {#each paths as p, i}
        {#if area && i === 0 && p.fill}
            <path class="dlabsos-sparkline-fill tone-{p.tone}" d={p.fill} />
        {/if}
        {#if p.line}
            <path class="dlabsos-sparkline-line tone-{p.tone}" d={p.line} />
        {/if}
    {/each}
</svg>

<style>
    @layer dlabsos.components {
    .dlabsos-sparkline { display: block; width: 100%; overflow: visible; }
    .dlabsos-sparkline-line { fill: none; stroke: var(--spark-color); stroke-width: 1.5; stroke-linejoin: round; stroke-linecap: round; vector-effect: non-scaling-stroke; }
    .dlabsos-sparkline-fill { fill: var(--spark-color); opacity: 0.16; stroke: none; }
    .tone-info { --spark-color: var(--dlabsos-blue); }
    .tone-success { --spark-color: var(--dlabsos-green); }
    .tone-warn { --spark-color: var(--dlabsos-warn); }
    .tone-danger { --spark-color: var(--dlabsos-danger); }
    .tone-accent { --spark-color: var(--dlabsos-purple); }
    .tone-neutral { --spark-color: var(--dlabsos-text-muted); }
    }
</style>
