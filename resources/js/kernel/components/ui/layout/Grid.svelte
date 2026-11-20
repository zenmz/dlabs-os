<!-- Responsive grid: `cols='auto'` reflows via auto-fit/minmax, `cols=N` is N equal columns, `min` is the auto-mode column minimum, `gap` is a token index or CSS value. -->
<script>
    export let cols = 'auto'; // 'auto' | number
    export let min = '12rem'; // min column width in auto-fit
    export let gap = 4; // --dlabsos-space-N index or CSS value
    export let alignItems = undefined;

    $: gapCss = typeof gap === 'number' ? `var(--dlabsos-space-${gap})` : gap;
    // min(min, 100%) prevents overflow when the container is narrower than `min`.
    $: template = cols === 'auto' ? `repeat(auto-fit, minmax(min(${min}, 100%), 1fr))` : `repeat(${cols}, minmax(0, 1fr))`;
</script>

<div
    class="dlabsos-grid"
    style="grid-template-columns:{template}; gap:{gapCss};{alignItems ? ` align-items:${alignItems};` : ''}"
>
    <slot />
</div>
