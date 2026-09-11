<!--
  TreeView — navigator hierarkis (VS Solution Explorer / Xcode navigator).
  Membungkus atom .dlabsos-tree*. `nodes` = array { id, label, icon?, children? }.
  bind:selectedId untuk seleksi. Rekursif via <svelte:self>. Emit 'select'.
  @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import { resolveIcon } from '../../icons.js';

    export let nodes = [];
    export let selectedId = undefined;
    export let level = 0;

    const dispatch = createEventDispatcher();
    let openSet = {};

    function toggle(node) {
        if (node.children?.length) openSet[node.id] = !openSet[node.id];
    }
    function pick(node) {
        selectedId = node.id;
        dispatch('select', node);
    }
</script>

<div class="dlabsos-tree" role={level === 0 ? 'tree' : 'group'}>
    {#each nodes as node}
        {@const hasChildren = node.children?.length}
        {@const IconCmp = typeof node.icon === 'string' ? resolveIcon(node.icon) : node.icon}
        <button
            class="dlabsos-tree-node"
            class:is-selected={selectedId === node.id}
            type="button"
            style="padding-left: {level * 0.9 + 0.25}rem"
            on:click={() => {
                toggle(node);
                pick(node);
            }}
        >
            {#if hasChildren}
                <span class="dlabsos-tree-chevron" class:is-open={openSet[node.id]}>
                    <ChevronRight size={13} strokeWidth={2} />
                </span>
            {:else}
                <span class="dlabsos-tree-spacer"></span>
            {/if}
            {#if IconCmp}<svelte:component this={IconCmp} size={14} strokeWidth={1.7} />{/if}
            <span class="dlabsos-tree-label">{node.label}</span>
        </button>
        {#if hasChildren && openSet[node.id]}
            <svelte:self nodes={node.children} bind:selectedId level={level + 1} on:select />
        {/if}
    {/each}
</div>

<style>
    @layer dlabsos.components {
        /* TreeView — navigator hierarkis (VS Solution Explorer / Xcode navigator). */
        .dlabsos-tree { font-size: var(--dlabsos-fs-sm); }
        .dlabsos-tree-node {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
            width: 100%;
            padding: var(--dlabsos-space-1) var(--dlabsos-space-2);
            border: none;
            background: transparent;
            color: var(--dlabsos-text);
            cursor: pointer;
            text-align: left;
            border-radius: var(--dlabsos-radius-sm);
        }
        .dlabsos-tree-node:hover { background: var(--dlabsos-surface-hover); }
        .dlabsos-tree-node.is-selected { background: rgb(var(--dlabsos-blue-rgb) / 0.15); color: var(--dlabsos-blue); }
        .dlabsos-tree-chevron { flex-shrink: 0; transition: transform 0.12s; color: var(--dlabsos-text-muted); }
        .dlabsos-tree-chevron.is-open { transform: rotate(90deg); }
        .dlabsos-tree-spacer { width: 0.875rem; flex-shrink: 0; }
        .dlabsos-tree-label { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    }
</style>
