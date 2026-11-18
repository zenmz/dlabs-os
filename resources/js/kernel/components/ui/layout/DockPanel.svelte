<!--
  DockPanel — grup panel bertab yang bisa dilipat (versi ringkas paradigma VS
  docking: dock + tab + collapse; float/drag antar zona belum). Membungkus atom
  .dlabsos-dockpanel*. tabs = { id, label }[]; bind:active tab terpilih; bind:open
  lipat/buka. Konten per tab via slot default (let:active). @dlabsos/ui.
-->
<script>
    import ChevronDown from '@lucide/svelte/icons/chevron-down';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import { t as tr } from '../../../lib/i18n/index.js';

    export let tabs = [];
    export let active = undefined;
    export let open = true;

    $: if (active === undefined && tabs.length) active = tabs[0].id;
</script>

<div class="dlabsos-dockpanel">
    <div class="dlabsos-dockpanel-tabs">
        {#each tabs as t}
            <button
                class="dlabsos-dockpanel-tab"
                class:is-active={active === t.id && open}
                type="button"
                on:click={() => {
                    active = t.id;
                    open = true;
                }}
            >
                {t.label}
            </button>
        {/each}
        <span class="dlabsos-dockpanel-spacer"></span>
        <button class="dlabsos-dockpanel-collapse" type="button" aria-label={open ? $tr('ui.dockPanel.collapse') : $tr('ui.dockPanel.expand')} on:click={() => (open = !open)}>
            {#if open}<ChevronDown size={15} strokeWidth={2} />{:else}<ChevronRight size={15} strokeWidth={2} />{/if}
        </button>
    </div>
    {#if open}
        <div class="dlabsos-dockpanel-body"><slot {active} /></div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        /* DockPanel — grup tab tool-window (hand-roll ringkas). */
        .dlabsos-dockpanel {
            display: flex;
            flex-direction: column;
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            overflow: hidden;
        }
        .dlabsos-dockpanel-tabs {
            display: flex;
            align-items: stretch;
            background: var(--dlabsos-panel-bg-muted);
            border-bottom: 1px solid var(--dlabsos-divider);
        }
        .dlabsos-dockpanel-tab {
            display: inline-flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            border: none;
            background: transparent;
            color: var(--dlabsos-text-muted);
            cursor: pointer;
            font-size: var(--dlabsos-fs-xs);
            text-transform: uppercase;
            letter-spacing: 0.03em;
            font-weight: 700;
            border-right: 1px solid var(--dlabsos-divider);
        }
        .dlabsos-dockpanel-tab.is-active { background: var(--dlabsos-panel-bg); color: var(--dlabsos-text); }
        .dlabsos-dockpanel-spacer { flex: 1; border-right: 1px solid var(--dlabsos-divider); }
        .dlabsos-dockpanel-collapse {
            border: none; background: transparent; color: var(--dlabsos-text-muted);
            cursor: pointer; padding: 0 var(--dlabsos-space-2);
        }
        .dlabsos-dockpanel-body { padding: var(--dlabsos-space-3); font-size: var(--dlabsos-fs-sm); }
    }
</style>
