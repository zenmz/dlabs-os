<!--
  DockLayout — docking multi-zona (versi ringkas VS): beberapa zona bersebelahan,
  tiap zona punya tab; tab bisa DISERET antar zona (svelte-dnd-action, type sama).
  Untuk panel mengambang pakai <FloatingPanel>. Membungkus atom .dlabsos-docklayout*.
  zones = [{ id, title, items: [{ id, title }] }] (item WAJIB punya id). bind:zones,
  emit 'change'. Konten panel via slot default (let:panel). @dlabsos/ui.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import { dndzone } from 'svelte-dnd-action';
    import { createEventDispatcher } from 'svelte';

    export let zones = [];
    export let flipDurationMs = 150;

    const dispatch = createEventDispatcher();
    let active = {}; // zoneId -> panelId
    // Highlight drop-target di-theme (default svelte-dnd-action = outline kuning).
    const dropTargetStyle = { outline: '2px dashed rgb(var(--dlabsos-blue-rgb) / 0.6)', 'border-radius': '0.4rem' };

    function setItems(zoneId, items) {
        zones = zones.map((z) => (z.id === zoneId ? { ...z, items } : z));
    }
    function onConsider(zoneId, e) {
        setItems(zoneId, e.detail.items);
    }
    function onFinalize(zoneId, e) {
        setItems(zoneId, e.detail.items);
        dispatch('change', zones);
    }
    const activeId = (zone) => active[zone.id] ?? zone.items[0]?.id;
</script>

<div class="dlabsos-docklayout">
    {#each zones as zone (zone.id)}
        <div class="dlabsos-docklayout-zone">
            <div
                class="dlabsos-docklayout-tabs"
                use:dndzone={{ items: zone.items, flipDurationMs, type: 'dock-tab', dropTargetStyle }}
                on:consider={(e) => onConsider(zone.id, e)}
                on:finalize={(e) => onFinalize(zone.id, e)}
            >
                {#each zone.items as p (p.id)}
                    <button class="dlabsos-docklayout-tab" class:is-active={activeId(zone) === p.id} on:click={() => (active = { ...active, [zone.id]: p.id })}>
                        <span>{p.title}</span>
                    </button>
                {/each}
            </div>
            <div class="dlabsos-docklayout-body">
                {#if zone.items.length}
                    {#each zone.items as p (p.id)}
                        {#if activeId(zone) === p.id}
                            <slot panel={p} />
                        {/if}
                    {/each}
                {:else}
                    <div class="dlabsos-docklayout-empty">{$tr('ui.dock.empty')}</div>
                {/if}
            </div>
        </div>
    {/each}
</div>

<style>
    @layer dlabsos.components {
        /* DockLayout — beberapa zona ber-tab, tab bisa diseret antar zona. */
        .dlabsos-docklayout { display: flex; gap: var(--dlabsos-space-2); height: 100%; align-items: stretch; }
        .dlabsos-docklayout-zone {
            flex: 1;
            min-width: 0;
            display: flex;
            flex-direction: column;
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            overflow: hidden;
            background: var(--dlabsos-panel-bg);
        }
        .dlabsos-docklayout-tabs {
            display: flex;
            align-items: stretch;
            min-height: 1.9rem;
            background: var(--dlabsos-panel-bg-muted);
            border-bottom: 1px solid var(--dlabsos-divider);
            overflow-x: auto;
        }
        .dlabsos-docklayout-tab {
            display: inline-flex;
            align-items: center;
            max-width: 8rem;
            min-width: 0;
            padding: var(--dlabsos-space-1) var(--dlabsos-space-3);
            border: none;
            border-right: 1px solid var(--dlabsos-divider);
            background: transparent;
            color: var(--dlabsos-text-muted);
            cursor: grab;
            font-size: var(--dlabsos-fs-xs);
            font-weight: 600;
        }
        .dlabsos-docklayout-tab span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        .dlabsos-docklayout-tab:active { cursor: grabbing; }
        .dlabsos-docklayout-tab.is-active { background: var(--dlabsos-panel-bg); color: var(--dlabsos-text); }
        /* Outline fokus/keyboard-drag (svelte-dnd-action) di-theme, bukan biru default. */
        .dlabsos-docklayout-tab:focus-visible {
            outline: 2px solid rgb(var(--dlabsos-blue-rgb) / 0.5);
            outline-offset: 1px;
        }
        .dlabsos-docklayout-body { flex: 1; overflow: auto; padding: var(--dlabsos-space-3); font-size: var(--dlabsos-fs-sm); }
        .dlabsos-docklayout-empty { padding: var(--dlabsos-space-3); color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); text-align: center; }
    }
</style>
