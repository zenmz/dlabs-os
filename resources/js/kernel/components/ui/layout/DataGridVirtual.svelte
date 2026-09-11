<!--
  DataGridVirtual — DataGrid dengan virtualisasi baris (windowing) untuk ribuan
  baris tanpa lag. Komposisi header sortable + body @tanstack/svelte-virtual (div-
  grid, bukan <table>, supaya baris bisa diposisikan absolut). columns = { key,
  label, sortable?, align?, width? (CSS track) }; rows = objek. Slot `cell`
  (let:row let:column). Untuk data kecil pakai <DataGrid> (Table). @dlabsos/ui.
-->
<script>
    import { createVirtualizer } from '@tanstack/svelte-virtual';
    import ChevronUp from '@lucide/svelte/icons/chevron-up';
    import ChevronDown from '@lucide/svelte/icons/chevron-down';

    export let columns = [];
    export let rows = [];
    export let rowHeight = 34; // px
    export let height = '20rem';

    let sortKey = null;
    let sortDir = 1;
    let viewport;

    function toggleSort(c) {
        if (!c.sortable) return;
        if (sortKey === c.key) {
            if (sortDir === 1) sortDir = -1;
            else sortKey = null;
        } else {
            sortKey = c.key;
            sortDir = 1;
        }
    }

    $: sorted = sortKey
        ? [...rows].sort((a, b) => {
              const av = a[sortKey], bv = b[sortKey];
              if (av === bv) return 0;
              return (av > bv ? 1 : -1) * sortDir;
          })
        : rows;

    $: template = columns.map((c) => c.width ?? '1fr').join(' ');
    $: virtualizer = createVirtualizer({
        count: sorted.length,
        getScrollElement: () => viewport,
        estimateSize: () => rowHeight,
        overscan: 8,
    });
</script>

<div class="dlabsos-dgv">
    <div class="dlabsos-dgv-head" style="grid-template-columns:{template}">
        {#each columns as col}
            <button class="dlabsos-dgv-th" class:is-sortable={col.sortable} style={col.align === 'right' ? 'justify-content:flex-end' : ''} on:click={() => toggleSort(col)}>
                {col.label ?? col.key}
                {#if col.sortable && sortKey === col.key}
                    {#if sortDir === 1}<ChevronUp size={12} strokeWidth={2.2} />{:else}<ChevronDown size={12} strokeWidth={2.2} />{/if}
                {/if}
            </button>
        {/each}
    </div>
    <div class="dlabsos-vlist" bind:this={viewport} style="height:{height}; border:none; border-radius:0">
        <div class="dlabsos-vlist-inner" style="height:{$virtualizer.getTotalSize()}px">
            {#each $virtualizer.getVirtualItems() as vr (vr.key)}
                <div class="dlabsos-vlist-row dlabsos-dgv-row" style="transform:translateY({vr.start}px); height:{vr.size}px; grid-template-columns:{template}">
                    {#each columns as col}
                        <div class="dlabsos-dgv-cell" style={col.align ? `text-align:${col.align}` : ''}>
                            <slot name="cell" row={sorted[vr.index]} column={col}>{sorted[vr.index][col.key]}</slot>
                        </div>
                    {/each}
                </div>
            {/each}
        </div>
    </div>
</div>

<style>
    @layer dlabsos.components {
        /* DataGridVirtual — header grid + body virtualized (div-based).
           Catatan: .dlabsos-vlist* SHARED dgn VirtualList — tetap global di app.css. */
        .dlabsos-dgv { border: 1px solid var(--dlabsos-panel-border); border-radius: var(--dlabsos-radius-md); overflow: hidden; }
        .dlabsos-dgv-head {
            display: grid;
            background: var(--dlabsos-panel-bg-muted);
            border-bottom: 1px solid var(--dlabsos-panel-border);
        }
        .dlabsos-dgv-th {
            display: flex;
            align-items: center;
            gap: 0.2rem;
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            border: none;
            background: transparent;
            color: var(--dlabsos-text-muted);
            font-size: var(--dlabsos-fs-xs);
            text-transform: uppercase;
            letter-spacing: 0.03em;
            font-weight: 700;
            text-align: left;
        }
        .dlabsos-dgv-th.is-sortable { cursor: pointer; }
        .dlabsos-dgv-th.is-sortable:hover { color: var(--dlabsos-text); }
        .dlabsos-dgv-row { display: grid; align-items: center; border-bottom: 1px solid var(--dlabsos-divider); }
        .dlabsos-dgv-row:hover { background: var(--dlabsos-surface-hover); }
        .dlabsos-dgv-cell { padding: var(--dlabsos-space-2) var(--dlabsos-space-3); font-size: var(--dlabsos-fs-sm); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    }
</style>
