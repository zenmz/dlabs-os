<!--
  Chip — tag dengan tombol hapus opsional. Membungkus atom .dlabsos-chip. Kalau
  `removable`, tampilkan tombol × dan emit event 'remove'. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import X from '@lucide/svelte/icons/x';
    import { t } from '../../../lib/i18n/index.js';

    export let label = '';
    export let removable = false;

    const dispatch = createEventDispatcher();
</script>

<span class="dlabsos-chip" class:is-static={!removable}>
    {#if label}{label}{:else}<slot />{/if}
    {#if removable}
        <button class="dlabsos-chip-x" type="button" aria-label={$t('ui.chip.remove')} on:click={() => dispatch('remove')}>
            <X size={12} strokeWidth={2} />
        </button>
    {/if}
</span>

<style>
    @layer dlabsos.components {
    .dlabsos-chip {
        display: inline-flex;
        align-items: center;
        gap: 0.3rem;
        padding: 0.1rem 0.2rem 0.1rem 0.5rem;
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-surface-hover);
        color: var(--dlabsos-text);
        font-size: var(--dlabsos-fs-xs);
    }
    .dlabsos-chip.is-static { padding-right: 0.5rem; }
    .dlabsos-chip-x {
        display: inline-flex;
        border: none;
        background: transparent;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
        padding: 0.1rem;
        border-radius: var(--dlabsos-radius-full);
    }
    .dlabsos-chip-x:hover { color: var(--dlabsos-danger); }
    }
</style>
