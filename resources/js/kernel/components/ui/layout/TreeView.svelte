<!--
  TreeView — hierarchical navigator (VS Solution Explorer / Xcode navigator). Wraps the .dlabsos-tree* atoms.
  `nodes` = array { id, label, icon?, children?, muted?, tone? }, rendered flat from visible rows (lib/treeNav.js).
  bind:selectedId for selection; bind:expanded ({[id]: bool}) and bind:childrenCache ({[id]: node[]}) for shared/persisted state.
  Lazy children via getChildren(node). Events: select (node), activate (leaf node/Enter), expandchange ({id, open, node}).
  Slots: icon, label, actions, trailing, loading, empty. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher, tick } from 'svelte';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import { resolveIcon } from '../../icons.js';
    import { t } from '../../../lib/i18n/index.js';
    import { ancestorsOf, flattenVisible } from '../../../lib/treeNav.js';

    export let nodes = [];
    export let selectedId = undefined;
    export let idKey = 'id';
    export let getId = undefined;
    export let getChildren = undefined;
    export let hasChildren = undefined;
    export let expanded = {};
    export let defaultExpanded = false;
    export let childrenCache = {};
    export let loadingIds = {};
    export let toggleOnSelect = true;

    const dispatch = createEventDispatcher();
    const TONES = ['warn', 'danger', 'success', 'accent'];

    let focusId;
    let els = {};

    $: idOf = getId ?? ((n) => n[idKey]);

    function build(list, expandedMap, cache) {
        const kidsOf = (n) => (Array.isArray(n.children) ? n.children : cache[idOf(n)]);
        const expandable = (n) =>
            hasChildren
                ? !!hasChildren(n)
                : Array.isArray(n.children)
                  ? n.children.length > 0
                  : !!getChildren;
        const open = (n) => expandedMap[idOf(n)] ?? !!(typeof defaultExpanded === 'function' ? defaultExpanded(n) : defaultExpanded);
        return { kidsOf, open, rows: flattenVisible(list, { getId: idOf, getKids: kidsOf, isOpen: open, hasKids: expandable }) };
    }

    // Function/option props are named explicitly so they become reactive dependencies (build() reads them from scope).
    $: view = (defaultExpanded, hasChildren, getChildren, getId, idKey, build(nodes, expanded, childrenCache));
    $: flat = view.rows;
    $: tabId = [focusId, selectedId].find((id) => id !== undefined && flat.some((r) => r.id === id)) ?? flat[0]?.id;

    async function ensureLoaded(node) {
        const id = idOf(node);
        if (!getChildren || Array.isArray(node.children) || childrenCache[id] !== undefined || loadingIds[id]) return;
        loadingIds = { ...loadingIds, [id]: true };
        let kids;
        try {
            kids = (await getChildren(node)) ?? [];
        } catch {
            kids = [];
        }
        childrenCache = { ...childrenCache, [id]: kids };
        loadingIds = { ...loadingIds, [id]: false };
    }

    // Folders that are open but have no children yet (restored state / defaultExpanded) load automatically.
    $: if (getChildren) for (const r of flat) if (r.hasKids && view.open(r.node)) ensureLoaded(r.node);

    async function setOpen(row, open) {
        expanded = { ...expanded, [row.id]: open };
        if (open) await ensureLoaded(row.node);
        dispatch('expandchange', { id: row.id, open, node: row.node });
    }

    function reveal(id, list, cache) {
        if (id === undefined) return;
        const path = ancestorsOf(list, id, { getId: idOf, getKids: (n) => (Array.isArray(n.children) ? n.children : cache[idOf(n)]) });
        if (!path?.length) return;
        const { open } = build(list, expanded, cache);
        const byId = new Map();
        const index = (l) => l?.forEach((n) => { byId.set(idOf(n), n); index(Array.isArray(n.children) ? n.children : cache[idOf(n)]); });
        index(list);
        const closed = path.filter((p) => !open(byId.get(p)));
        if (!closed.length) return;
        expanded = { ...expanded, ...Object.fromEntries(closed.map((p) => [p, true])) };
        for (const p of closed) dispatch('expandchange', { id: p, open: true, node: byId.get(p) });
    }
    $: reveal(selectedId, nodes, childrenCache);

    function pick(row) {
        focusId = row.id;
        if (row.hasKids && toggleOnSelect) setOpen(row, !view.open(row.node));
        selectedId = row.id;
        dispatch('select', row.node);
        if (!row.hasKids) dispatch('activate', row.node);
    }

    async function focusRow(row) {
        if (!row) return;
        focusId = row.id;
        await tick();
        els[row.id]?.focus();
    }

    function onKeydown(e, row) {
        if (e.target !== e.currentTarget) return;
        const i = flat.indexOf(row);
        const open = view.open(row.node);
        let handled = true;
        switch (e.key) {
            case 'ArrowDown': focusRow(flat[i + 1]); break;
            case 'ArrowUp': focusRow(flat[i - 1]); break;
            case 'Home': focusRow(flat[0]); break;
            case 'End': focusRow(flat[flat.length - 1]); break;
            case 'ArrowRight':
                if (!row.hasKids) break;
                if (!open) setOpen(row, true);
                else if (flat[i + 1]?.parentId === row.id) focusRow(flat[i + 1]);
                break;
            case 'ArrowLeft':
                if (row.hasKids && open) setOpen(row, false);
                else focusRow(flat.find((r) => r.id === row.parentId));
                break;
            case 'Enter':
            case ' ':
                pick(row);
                break;
            default: handled = false;
        }
        if (handled) e.preventDefault();
    }
</script>

<div class="dlabsos-tree" role="tree">
    {#each flat as row (row.id)}
        {@const node = row.node}
        {@const open = view.open(node)}
        {@const IconCmp = typeof node.icon === 'string' ? resolveIcon(node.icon) : node.icon}
        <div
            bind:this={els[row.id]}
            class="dlabsos-tree-node"
            class:is-selected={selectedId === row.id}
            class:is-muted={node.muted}
            role="treeitem"
            tabindex={row.id === tabId ? 0 : -1}
            aria-level={row.level + 1}
            aria-selected={selectedId === row.id}
            aria-expanded={row.hasKids ? open : undefined}
            style="padding-left: {row.level * 0.9 + 0.25}rem"
            on:click={() => pick(row)}
            on:keydown={(e) => onKeydown(e, row)}
        >
            {#if row.hasKids}
                <span class="dlabsos-tree-chevron" class:is-open={open}>
                    <ChevronRight size={13} strokeWidth={2} />
                </span>
            {:else}
                <span class="dlabsos-tree-spacer"></span>
            {/if}
            <span class="dlabsos-tree-icon" class:tone-warn={node.tone === 'warn'} class:tone-danger={node.tone === 'danger'} class:tone-success={node.tone === 'success'} class:tone-accent={node.tone === 'accent'}>
                <slot name="icon" {node} {open}>
                    {#if IconCmp}<svelte:component this={IconCmp} size={14} strokeWidth={1.7} />{/if}
                </slot>
            </span>
            <span class="dlabsos-tree-label"><slot name="label" {node}>{node.label}</slot></span>
            {#if $$slots.actions}
                <!-- svelte-ignore a11y-click-events-have-key-events a11y-no-static-element-interactions -->
                <span class="dlabsos-tree-actions" on:click|stopPropagation>
                    <slot name="actions" {node} />
                </span>
            {/if}
            <slot name="trailing" {node} />
        </div>
        {#if row.hasKids && open && getChildren}
            {#if loadingIds[row.id]}
                <div class="dlabsos-tree-hint" role="none" style="padding-left: {(row.level + 1) * 0.9 + 0.25}rem">
                    <slot name="loading" {node}>{$t('tree.loading')}</slot>
                </div>
            {:else if view.kidsOf(node)?.length === 0}
                <div class="dlabsos-tree-hint" role="none" style="padding-left: {(row.level + 1) * 0.9 + 0.25}rem">
                    <slot name="empty" {node}>{$t('tree.empty')}</slot>
                </div>
            {/if}
        {/if}
    {/each}
</div>

<style>
    @layer dlabsos.components {
        /* TreeView — hierarchical navigator (VS Solution Explorer / Xcode navigator). */
        .dlabsos-tree { --dlabsos-tree-row-h: 1.6rem; font-size: var(--dlabsos-fs-sm); }
        .dlabsos-tree-node {
            position: relative;
            box-sizing: border-box;
            height: var(--dlabsos-tree-row-h);
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
            width: 100%;
            padding: 0 var(--dlabsos-space-2);
            border: none;
            background: transparent;
            color: var(--dlabsos-text);
            cursor: pointer;
            text-align: left;
            border-radius: var(--dlabsos-radius-sm);
        }
        .dlabsos-tree-node:hover { background: var(--dlabsos-surface-hover); }
        .dlabsos-tree-node:focus-visible { outline: 2px solid var(--dlabsos-blue); outline-offset: -2px; }
        .dlabsos-tree-node.is-muted { opacity: 0.55; }
        .dlabsos-tree-node.is-selected { background: rgb(var(--dlabsos-blue-rgb) / 0.15); color: var(--dlabsos-blue); }
        .dlabsos-tree-chevron { flex-shrink: 0; transition: transform 0.12s; color: var(--dlabsos-text-muted); }
        .dlabsos-tree-chevron.is-open { transform: rotate(90deg); }
        .dlabsos-tree-spacer { width: 0.875rem; flex-shrink: 0; }
        .dlabsos-tree-icon { display: inline-flex; flex-shrink: 0; }
        .dlabsos-tree-icon:empty { display: none; }
        .dlabsos-tree-icon.tone-warn { color: var(--dlabsos-warn); }
        .dlabsos-tree-icon.tone-danger { color: var(--dlabsos-danger); }
        .dlabsos-tree-icon.tone-success { color: var(--dlabsos-green); }
        .dlabsos-tree-icon.tone-accent { color: var(--dlabsos-blue); }
        /* Overlay on the right edge: appears via opacity, never changes row height/width. */
        .dlabsos-tree-actions {
            position: absolute;
            top: 0;
            right: var(--dlabsos-space-2);
            bottom: 0;
            display: inline-flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
            padding-left: var(--dlabsos-space-2);
            background: var(--dlabsos-panel-bg);
            box-shadow: calc(-1 * var(--dlabsos-space-2)) 0 var(--dlabsos-space-2) var(--dlabsos-panel-bg);
            opacity: 0;
            pointer-events: none;
        }
        .dlabsos-tree-node:hover .dlabsos-tree-actions,
        .dlabsos-tree-node:focus-within .dlabsos-tree-actions { opacity: 1; pointer-events: auto; }
        .dlabsos-tree-actions :global(.dlabsos-btn) {
            min-height: 0;
            height: var(--dlabsos-affordance-size);
        }
        .dlabsos-tree-actions :global(.dlabsos-btn.icon-only) { width: var(--dlabsos-affordance-size); padding: 0; }
        .dlabsos-tree-hint { padding-block: 0.1rem; font-style: italic; color: var(--dlabsos-text-muted); }
        .dlabsos-tree-label { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    }
</style>
