<!--
  Stack — susun anak secara vertikal (default) atau horizontal dengan gap konsisten
  dari token. Membungkus atom .dlabsos-stack. `direction` column|row; `gap` index
  --dlabsos-space-N atau CSS; `align`/`justify` = align-items/justify-content;
  `wrap` mengizinkan pembungkusan (berguna untuk row responsif). Opsional (default
  mati): `fill` mengisi sisa ruang induk (flex:1, min-size 0, height 100%), `scroll`
  menggulir isinya (overflow:auto), `pad` = padding (index --dlabsos-space-N atau CSS), `surface='grouped'` = latar
  tint grup transparan di belakang kartu putih (gaya macOS Settings). @dlabsos/ui.
-->
<script>
    export let direction = 'column'; // column | row
    export let gap = 3;
    export let align = undefined;
    export let justify = undefined;
    export let wrap = false;
    export let fill = false;
    export let scroll = false;
    export let pad = undefined;
    export let surface = undefined; // undefined | 'grouped' (translucent group tint behind white cards, macOS Settings style)

    $: gapCss = typeof gap === 'number' ? `var(--dlabsos-space-${gap})` : gap;
    $: padCss = typeof pad === 'number' ? `var(--dlabsos-space-${pad})` : pad;
</script>

<div
    class="dlabsos-stack"
    style="flex-direction:{direction}; gap:{gapCss};{align ? ` align-items:${align};` : ''}{justify ? ` justify-content:${justify};` : ''}{wrap ? ' flex-wrap:wrap;' : ''}{fill ? ' flex:1 1 0; min-height:0; min-width:0; height:100%;' : ''}{scroll ? ' overflow:auto;' : ''}{padCss ? ` padding:${padCss};` : ''}{surface === 'grouped' ? ' background:var(--dlabsos-group-bg);' : ''}"
>
    <slot />
</div>
