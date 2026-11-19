<!--
  Kanban — papan kolom drag-and-drop (task board), di atas svelte-dnd-action. Kartu
  bisa diseret dalam & antar kolom. Membungkus atom .dlabsos-kanban*. columns =
  [{ id, title, items: [{ id, ... }] }] (item WAJIB punya id unik). bind:columns,
  emit 'change' saat drop. Render kartu via slot `card` (let:item); slot opsional `footer`
  (let:column) di kaki tiap kolom, mis. tambah-cepat. @dlabsos/ui.
-->
<script>
    import { dndzone } from 'svelte-dnd-action';
    import { createEventDispatcher } from 'svelte';

    export let columns = [];
    export let flipDurationMs = 150;

    const dispatch = createEventDispatcher();
    // Highlight drop-target di-theme (default svelte-dnd-action = outline kuning).
    const dropTargetStyle = { outline: '2px dashed rgb(var(--dlabsos-blue-rgb) / 0.6)', 'border-radius': 'var(--dlabsos-radius-sm)' };

    function setItems(colId, items) {
        columns = columns.map((c) => (c.id === colId ? { ...c, items } : c));
    }
    function onConsider(colId, e) {
        setItems(colId, e.detail.items);
    }
    function onFinalize(colId, e) {
        setItems(colId, e.detail.items);
        dispatch('change', columns);
    }
</script>

<div class="dlabsos-kanban">
    {#each columns as col (col.id)}
        <div class="dlabsos-kanban-col">
            <div class="dlabsos-kanban-colhead">
                <span>{col.title}</span>
                <span class="dlabsos-badge">{col.items.length}</span>
            </div>
            <div
                class="dlabsos-kanban-list"
                use:dndzone={{ items: col.items, flipDurationMs, dropTargetStyle }}
                on:consider={(e) => onConsider(col.id, e)}
                on:finalize={(e) => onFinalize(col.id, e)}
            >
                {#each col.items as item (item.id)}
                    <div class="dlabsos-kanban-card">
                        <slot name="card" {item}>{item.title ?? item.id}</slot>
                    </div>
                {/each}
            </div>
            {#if $$slots.footer}
                <div class="dlabsos-kanban-foot"><slot name="footer" column={col} /></div>
            {/if}
        </div>
    {/each}
</div>

<style>
    @layer dlabsos.components {
        /* Kanban (svelte-dnd-action). (.dlabsos-badge = utility global) */
        .dlabsos-kanban { display: flex; gap: var(--dlabsos-space-3); overflow-x: auto; align-items: flex-start; }
        .dlabsos-kanban-col {
            flex: 0 0 14rem;
            display: flex;
            flex-direction: column;
            background: var(--dlabsos-panel-bg-muted);
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            max-height: 100%;
        }
        .dlabsos-kanban-colhead {
            display: flex;
            align-items: center;
            justify-content: space-between;
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            border-bottom: 1px solid var(--dlabsos-divider);
            font-size: var(--dlabsos-fs-sm);
            font-weight: 600;
            color: var(--dlabsos-text);
        }
        .dlabsos-kanban-list {
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-2);
            padding: var(--dlabsos-space-2);
            min-height: 3rem;
            overflow-y: auto;
        }
        .dlabsos-kanban-foot {
            padding: 0 var(--dlabsos-space-2) var(--dlabsos-space-2);
        }
        .dlabsos-kanban-card {
            background: var(--dlabsos-panel-bg);
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-sm);
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            font-size: var(--dlabsos-fs-sm);
            color: var(--dlabsos-text);
            cursor: grab;
            box-shadow: var(--dlabsos-shadow-sm);
        }
        .dlabsos-kanban-card:active { cursor: grabbing; }
        /* Outline fokus/keyboard-drag (svelte-dnd-action) di-theme, bukan biru default. */
        .dlabsos-kanban-card:focus-visible {
            outline: 2px solid rgb(var(--dlabsos-blue-rgb) / 0.5);
            outline-offset: 1px;
        }
    }
</style>
