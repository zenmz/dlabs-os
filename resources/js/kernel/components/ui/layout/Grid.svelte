<!--
  Grid — layout grid responsif. Membungkus atom .dlabsos-grid. Default `cols='auto'`
  = kolom mengalir otomatis (`auto-fit` + `minmax`) sehingga kartu reflow sendiri saat
  lebar berubah (ganti monitor/resize) — bukan grid statis. `cols=N` = N kolom sama
  lebar. `min` = lebar minimum kolom saat auto. `gap` = index skala token (--dlabsos-
  space-N) atau CSS value. @dlabsos/ui.
-->
<script>
    export let cols = 'auto'; // 'auto' | number
    export let min = '12rem'; // lebar min kolom saat auto-fit
    export let gap = 4; // index --dlabsos-space-N atau CSS value
    export let alignItems = undefined;

    $: gapCss = typeof gap === 'number' ? `var(--dlabsos-space-${gap})` : gap;
    // min(min, 100%) mencegah overflow saat kontainer lebih sempit dari `min`.
    $: template = cols === 'auto' ? `repeat(auto-fit, minmax(min(${min}, 100%), 1fr))` : `repeat(${cols}, minmax(0, 1fr))`;
</script>

<div
    class="dlabsos-grid"
    style="grid-template-columns:{template}; gap:{gapCss};{alignItems ? ` align-items:${alignItems};` : ''}"
>
    <slot />
</div>
