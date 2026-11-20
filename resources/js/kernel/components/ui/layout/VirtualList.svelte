<!-- Windowed list on @tanstack/svelte-virtual; render rows via the `row` slot (let:item let:index). -->
<script>
    import { createEventDispatcher, onMount, tick } from 'svelte';
    import { createVirtualizer } from '@tanstack/svelte-virtual';

    export let items = [];
    export let estimateSize = 32; // px per row
    export let height = '18rem';
    export let overscan = 6;
    export let dynamic = false;
    export let getKey = null;
    export let anchor = 'start';
    export let lanes = 1;
    export let gap = 0; // px
    export let bare = false;
    export let reachThreshold = 200; // px
    export let initialIndex = null;

    const dispatch = createEventDispatcher();

    let viewport;
    let mounted = false;
    let positioned = anchor !== 'end' && initialIndex == null;
    let nearStart = false;
    let nearEnd = false;

    const virtualizer = createVirtualizer({
        count: items.length,
        getScrollElement: () => viewport,
        estimateSize: () => estimateSize,
        overscan,
    });

    let syncedCount = items.length;
    let syncedEstimate = estimateSize;

    async function sync() {
        const countChanged = items.length !== syncedCount;
        syncedCount = items.length;
        $virtualizer.setOptions({
            count: items.length,
            estimateSize: () => estimateSize,
            overscan,
            lanes,
            gap,
            getItemKey: getKey ? (i) => getKey(items[i], i) : undefined,
            anchorTo: anchor,
            followOnAppend: anchor === 'end',
        });
        if (estimateSize !== syncedEstimate) {
            syncedEstimate = estimateSize;
            $virtualizer.measure();
        }
        if (anchor === 'end' && countChanged) {
            // virtual-core scrolls before the new spacer height renders, so the browser clamps the anchor offset.
            await tick();
            const offset = $virtualizer.scrollOffset;
            if (viewport && offset != null && Math.abs(viewport.scrollTop - offset) > 1) viewport.scrollTop = offset;
        }
    }

    $: if (mounted) sync(items, estimateSize, overscan, lanes, gap, getKey, anchor);
    $: if (mounted) afterItemsChange(items);

    async function afterItemsChange() {
        await tick();
        if (!positioned && items.length > 0) {
            const place = () => (initialIndex == null ? scrollToEnd() : scrollToIndex(initialIndex, { align: 'center' }));
            place();
            requestAnimationFrame(() => {
                place();
                positioned = true;
                checkReach();
            });
            return;
        }
        nearStart = false;
        nearEnd = false;
        checkReach();
    }

    function checkReach() {
        if (!viewport || !positioned || items.length === 0) return;
        const { scrollTop, scrollHeight, clientHeight } = viewport;
        const atStart = scrollTop <= reachThreshold;
        const atEnd = scrollHeight - scrollTop - clientHeight <= reachThreshold;
        if (atStart && !nearStart) dispatch('reachstart');
        if (atEnd && !nearEnd) dispatch('reachend');
        nearStart = atStart;
        nearEnd = atEnd;
    }

    function measure(node) {
        if (dynamic) $virtualizer.measureElement(node);
    }

    export async function scrollToIndex(index, options = {}) {
        await tick();
        $virtualizer.scrollToIndex(index, options);
    }

    export async function scrollToEnd() {
        await tick();
        if (items.length > 0) $virtualizer.scrollToIndex(items.length - 1, { align: 'end' });
    }

    function rowStyle(row) {
        const size = dynamic ? '' : `height:${row.size}px;`;
        if (lanes <= 1) return `transform:translateY(${row.start}px); ${size}`;
        const width = `(100% - ${(lanes - 1) * gap}px) / ${lanes}`;
        return `transform:translateY(${row.start}px); ${size} width:calc(${width}); left:calc((${width} + ${gap}px) * ${row.lane});`;
    }

    onMount(() => {
        mounted = true;
    });
</script>

<div class="dlabsos-vlist" class:is-bare={bare} bind:this={viewport} style="height:{height}" on:scroll={checkReach}>
    <div class="dlabsos-vlist-inner" style="height:{$virtualizer.getTotalSize()}px">
        {#each $virtualizer.getVirtualItems() as row (row.key)}
            <div class="dlabsos-vlist-row" data-index={row.index} use:measure style={rowStyle(row)}>
                <slot name="row" item={items[row.index]} index={row.index}>{items[row.index]}</slot>
            </div>
        {/each}
    </div>
</div>
