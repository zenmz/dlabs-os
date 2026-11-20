<!--
  Table — simple data grid wrapping .dlabsos-table* (app.css).
    `columns` = array { key, label, align?, width?, title?, cellClass?(row) }; `rows` = array of objects.
    Slot `cell` (let:row let:column) for custom cells; default = row[column.key].
    `rowKey` (string | fn) = {#each} key; `rowClass(row, i)` = <tr> class (is-selected / is-active / is-muted).
    `interactiveRows` = focusable tr + Enter/Space. Events `rowclick` / `rowdblclick` {row, index, event}.
    Slots `empty` (colspan row) & `row` (replaces the whole <tr>).
    `sticky` + `maxHeight` = scroll wrapper with sticky header. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { trackedClass } from '../../../lib/trackedClass.svelte.js';
    import { fromControl, columnStyle } from '../../../lib/rowInteraction.js';

    export let columns = [];
    export let rows = [];
    export let rowKey = null;
    export let rowClass = null;
    export let interactiveRows = false;
    export let sticky = false;
    export let maxHeight = null;
    let klass = '';
    export { klass as class };

    const dispatch = createEventDispatcher();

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
</script>

{#if sticky}
    <div class="dlabsos-table-wrap" style={maxHeight ? `max-height:${maxHeight}` : ''}>
        <table class={klass || null}>
            <thead>
                <tr>
                    {#each columns as col}
                        <th style={columnStyle(col)} title={col.title ?? null}>{col.label ?? col.key}</th>
                    {/each}
                </tr>
            </thead>
            <tbody>
                {#each rows as row, index (keyOf(row, index))}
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
                                <td use:trackedClass={{ fn: col.cellClass, args: [row] }} style={columnStyle(col)}>
                                    <slot name="cell" {row} column={col}>{row[col.key]}</slot>
                                </td>
                            {/each}
                        </tr>
                    {/if}
                {/each}
                {#if !rows.length && $$slots.empty}
                    <tr><td colspan={columns.length}><slot name="empty" /></td></tr>
                {/if}
            </tbody>
        </table>
    </div>
{:else}
    <table class={klass || null}>
        <thead>
            <tr>
                {#each columns as col}
                    <th style={columnStyle(col)} title={col.title ?? null}>{col.label ?? col.key}</th>
                {/each}
            </tr>
        </thead>
        <tbody>
            {#each rows as row, index (keyOf(row, index))}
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
                            <td use:trackedClass={{ fn: col.cellClass, args: [row] }} style={columnStyle(col)}>
                                <slot name="cell" {row} column={col}>{row[col.key]}</slot>
                            </td>
                        {/each}
                    </tr>
                {/if}
            {/each}
            {#if !rows.length && $$slots.empty}
                <tr><td colspan={columns.length}><slot name="empty" /></td></tr>
            {/if}
        </tbody>
    </table>
{/if}

<style>
    @layer dlabsos.components {
        /* Border moves to the wrapper: a scrolled table's border-top would scroll out of view. */
        .dlabsos-table-wrap {
            overflow: auto;
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
        }
        .dlabsos-table-wrap > table { border: none; border-radius: 0; }
        .dlabsos-table-wrap th {
            position: sticky;
            top: 0;
            z-index: 1;
            background: var(--dlabsos-panel-bg-muted);
        }
    }
</style>
