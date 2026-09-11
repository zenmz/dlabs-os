<!--
  Stack — susun anak secara vertikal (default) atau horizontal dengan gap konsisten
  dari token. Membungkus atom .dlabsos-stack. `direction` column|row; `gap` index
  --dlabsos-space-N atau CSS; `align`/`justify` = align-items/justify-content;
  `wrap` mengizinkan pembungkusan (berguna untuk row responsif). @dlabsos/ui.
-->
<script>
    export let direction = 'column'; // column | row
    export let gap = 3;
    export let align = undefined;
    export let justify = undefined;
    export let wrap = false;

    $: gapCss = typeof gap === 'number' ? `var(--dlabsos-space-${gap})` : gap;
</script>

<div
    class="dlabsos-stack"
    style="flex-direction:{direction}; gap:{gapCss};{align ? ` align-items:${align};` : ''}{justify ? ` justify-content:${justify};` : ''}{wrap ? ' flex-wrap:wrap;' : ''}"
>
    <slot />
</div>
