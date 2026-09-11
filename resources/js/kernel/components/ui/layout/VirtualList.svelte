<!--
  VirtualList — render ribuan baris tanpa lag (windowing), di atas
  @tanstack/svelte-virtual. Membungkus atom .dlabsos-vlist*. items = array; render
  tiap baris via slot `row` (let:item let:index). `estimateSize` tinggi perkiraan
  baris (px), `height` tinggi viewport (CSS). Ini fondasi untuk DataGrid virtualized.
  @dlabsos/ui.
-->
<script>
    import { createVirtualizer } from '@tanstack/svelte-virtual';

    export let items = [];
    export let estimateSize = 32; // px per baris
    export let height = '18rem';
    export let overscan = 6;

    let viewport;

    $: virtualizer = createVirtualizer({
        count: items.length,
        getScrollElement: () => viewport,
        estimateSize: () => estimateSize,
        overscan,
    });
</script>

<div class="dlabsos-vlist" bind:this={viewport} style="height:{height}">
    <div class="dlabsos-vlist-inner" style="height:{$virtualizer.getTotalSize()}px">
        {#each $virtualizer.getVirtualItems() as row (row.key)}
            <div class="dlabsos-vlist-row" style="transform:translateY({row.start}px); height:{row.size}px">
                <slot name="row" item={items[row.index]} index={row.index}>{items[row.index]}</slot>
            </div>
        {/each}
    </div>
</div>
