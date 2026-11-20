<!-- Advanced Table: sortable sticky headers and resizable columns, with cell/empty/row slots and bindable sortKey/sortDir. Use DataGridVirtual for large data. -->
<script>
    import { createEventDispatcher } from 'svelte';
    import { trackedClass } from '../../../lib/trackedClass.svelte.js';
    import ChevronUp from '@lucide/svelte/icons/chevron-up';
    import ChevronDown from '@lucide/svelte/icons/chevron-down';
    import { sortRows } from '../../../lib/sortRows.js';
    import { fromControl, columnStyle } from '../../../lib/rowInteraction.js';

    export let columns = [];
    export let rows = [];
    export let sortKey = null;
    export let sortDir = null;
    export let nullsLast = true;
    export let tieBreak = null;
    export let rowKey = null;
    export let rowClass = null;
    export let interactiveRows = false;

    const dispatch = createEventDispatcher();
    let widths = {};

    function toggleSort(col) {
        if (!col.sortable) return;
        if (sortKey === col.key) {
            if (sortDir === 'asc') sortDir = 'desc';
            else { sortKey = null; sortDir = null; } // siklus: asc → desc → none
        } else {
            sortKey = col.key;
            sortDir = 'asc';
        }
        dispatch('sortchange', { key: sortKey, dir: sortDir });
    }

    // sortKey/sortDir are passed as arguments: legacy-template function calls do not track variables read inside.
    function ariaSort(col, key, dir) {
        if (!col.sortable) return null;
        if (key !== col.key || !dir) return 'none';
        return dir === 'asc' ? 'ascending' : 'descending';
    }

    $: sorted = sortKey
        ? sortRows(rows, { key: sortKey, dir: sortDir, column: columns.find((c) => c.key === sortKey), nullsLast, tieBreak })
        : rows;

    $: keyOf = (row, i) => {
        if (rowKey == null) return i;
        return typeof rowKey === 'function' ? rowKey(row, i) : row[rowKey];
    };

    function emit(name, e, row, index) {
        if (fromControl(e, e.currentTarget)) return;
        dispatch(name, { row, index, event: e });
    }

    function onKeydown(e, row, index) {
        if (!interactiveRows || e.target !== e.currentTarget) return;
        if (e.key !== 'Enter' && e.key !== ' ') return;
        e.preventDefault();
        dispatch('rowclick', { row, index, event: e });
    }

    function startResize(e, key) {
        e.stopPropagation();
        e.preventDefault();
        const startX = e.clientX;
        const th = e.currentTarget.closest('th');
        const startW = th.getBoundingClientRect().width;
        function move(ev) {
            widths = { ...widths, [key]: Math.max(48, startW + (ev.clientX - startX)) };
        }
        function up() {
            window.removeEventListener('pointermove', move);
            window.removeEventListener('pointerup', up);
        }
        window.addEventListener('pointermove', move);
        window.addEventListener('pointerup', up);
    }
</script>

<div class="dlabsos-datagrid-wrap">
    <table class="dlabsos-datagrid">
        <thead>
            <tr>
                {#each columns as col}
                    <th
                        class:is-sortable={col.sortable}
                        style={columnStyle({ width: col.width }, widths[col.key])}
                        title={col.title ?? null}
                        aria-sort={ariaSort(col, sortKey, sortDir)}
                        on:click={() => toggleSort(col)}
                    >
                        <span class="dlabsos-datagrid-th" style={col.align ? `text-align:${col.align}` : ''}>
                            {#if col.sortable}
                                <button type="button" class="dlabsos-datagrid-sortbtn">{col.label ?? col.key}</button>
                            {:else}
                                {col.label ?? col.key}
                            {/if}
                            {#if col.sortable && sortKey === col.key && sortDir}
                                <span class="dlabsos-datagrid-sort">
                                    {#if sortDir === 'asc'}<ChevronUp size={12} strokeWidth={2.2} />{:else}<ChevronDown size={12} strokeWidth={2.2} />{/if}
                                </span>
                            {/if}
                            <!-- svelte-ignore a11y-click-events-have-key-events a11y-no-noninteractive-element-interactions -->
                            <span
                                class="dlabsos-datagrid-resizer"
                                role="separator"
                                aria-orientation="vertical"
                                on:pointerdown={(e) => startResize(e, col.key)}
                                on:click|stopPropagation
                            ></span>
                        </span>
                    </th>
                {/each}
            </tr>
        </thead>
        <tbody>
            {#each sorted as row, index (keyOf(row, index))}
                {#if $$slots.row}
                    <slot name="row" {row} {index} />
                {:else}
                    <tr
                        use:trackedClass={{ fn: rowClass, args: [row, index] }}
                        tabindex={interactiveRows ? 0 : null}
                        on:click={(e) => emit('rowclick', e, row, index)}
                        on:dblclick={(e) => emit('rowdblclick', e, row, index)}
                        on:keydown={(e) => onKeydown(e, row, index)}
                    >
                        {#each columns as col}
                            <td use:trackedClass={{ fn: col.cellClass, args: [row] }} style={col.align ? `text-align:${col.align}` : ''}>
                                <slot name="cell" {row} column={col}>{row[col.key]}</slot>
                            </td>
                        {/each}
                    </tr>
                {/if}
            {/each}
            {#if !sorted.length && $$slots.empty}
                <tr><td colspan={columns.length}><slot name="empty" /></td></tr>
            {/if}
        </tbody>
    </table>
</div>

<style>
    @layer dlabsos.components {
        /* DataGrid — Table + header sortable/sticky + kolom resizable. */
        /* Outer frame with radius + overflow:auto, which also clips the header/last-row corners. */
        .dlabsos-datagrid-wrap {
            overflow: auto;
            max-height: 100%;
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
        }
        .dlabsos-datagrid {
            width: 100%;
            border-collapse: collapse;
            /* Neutralize the baseline :where(table) frame to avoid a double border; dlabsos.components beats dlabsos-base only for properties set here. */
            border: none;
            border-radius: 0;
            font-size: var(--dlabsos-fs-sm);
        }
        .dlabsos-datagrid th {
            position: sticky;
            top: 0;
            z-index: 1;
            background: var(--dlabsos-panel-bg-muted);
            text-align: left;
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            border-bottom: 1px solid var(--dlabsos-panel-border);
            font-size: var(--dlabsos-fs-xs);
            text-transform: uppercase;
            letter-spacing: 0.03em;
            color: var(--dlabsos-text-muted);
            white-space: nowrap;
            user-select: none;
        }
        .dlabsos-datagrid th.is-sortable { cursor: pointer; }
        .dlabsos-datagrid th.is-sortable:hover { color: var(--dlabsos-text); }
        .dlabsos-datagrid-sortbtn {
            all: unset;
            cursor: pointer;
            border-radius: var(--dlabsos-radius-sm);
        }
        .dlabsos-datagrid-sortbtn:focus-visible { outline: 2px solid rgb(var(--dlabsos-blue-rgb) / 0.6); outline-offset: 2px; }
        .dlabsos-datagrid-sort { display: inline-flex; vertical-align: middle; margin-left: 0.2rem; opacity: 0.7; }
        .dlabsos-datagrid td {
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            /* --dlabsos-divider-solid: the grid sits on a SOLID panel, where the transparent divider is invisible in light theme. */
            border-bottom: 1px solid var(--dlabsos-divider-solid);
        }
        .dlabsos-datagrid tbody tr:hover { background: var(--dlabsos-surface-hover); }
        /* No line on the last row, or its cell border doubles with the wrapper border; the baseline rule loses on layer order. */
        .dlabsos-datagrid tbody tr:last-child td { border-bottom: none; }
        .dlabsos-datagrid-resizer {
            position: absolute;
            top: 0;
            right: 0;
            width: 0.3rem;
            height: 100%;
            cursor: col-resize;
        }
        .dlabsos-datagrid th { position: sticky; }
        .dlabsos-datagrid th > .dlabsos-datagrid-th { position: relative; display: block; padding-right: 0.4rem; }
    }
</style>
