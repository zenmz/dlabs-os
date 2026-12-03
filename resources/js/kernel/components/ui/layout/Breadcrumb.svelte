<!--
  Breadcrumb — jejak navigasi hierarkis. Membungkus atom .dlabsos-breadcrumb*.
  items = array { label, id? }. Item terakhir = current (non-klik). Emit 'navigate'
  dengan item saat item non-terakhir diklik. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import { t as tr } from '../../../lib/i18n/index.js';

    export let items = [];
    const dispatch = createEventDispatcher();
</script>

<nav class="dlabsos-breadcrumb" aria-label={$tr('ui.breadcrumb.label')}>
    {#each items as item, i}
        {@const isLast = i === items.length - 1}
        <button
            class="dlabsos-breadcrumb-item"
            class:is-current={isLast}
            type="button"
            aria-current={isLast ? 'page' : undefined}
            disabled={isLast}
            on:click={() => !isLast && dispatch('navigate', item)}
        >
            {item.label}
        </button>
        {#if !isLast}<span class="dlabsos-breadcrumb-sep"><ChevronRight size={13} strokeWidth={2} /></span>{/if}
    {/each}
</nav>

<style>
    @layer dlabsos.components {
        .dlabsos-breadcrumb {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
            font-size: var(--dlabsos-fs-sm);
            color: var(--dlabsos-text-muted);
            flex-wrap: wrap;
        }
        .dlabsos-breadcrumb-item {
            border: none; background: transparent; padding: 0;
            color: var(--dlabsos-text-muted); cursor: pointer; font-size: inherit;
        }
        .dlabsos-breadcrumb-item.is-current { color: var(--dlabsos-text); font-weight: 600; cursor: default; }
        .dlabsos-breadcrumb-item:not(.is-current):hover { color: var(--dlabsos-blue); }
        .dlabsos-breadcrumb-sep { color: var(--dlabsos-text-muted); opacity: 0.6; }
    }
</style>
