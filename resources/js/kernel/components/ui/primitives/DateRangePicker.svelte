<!--
  DateRangePicker — pilih rentang tanggal (dari–sampai) dengan dua <input type=date>
  native (andal, tanpa dependency kalender berat). Membungkus atom .dlabsos-daterange.
  Saling membatasi: `to` tak boleh sebelum `from`. bind:from / bind:to. @dlabsos/ui.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import { createEventDispatcher } from 'svelte';

    export let from = '';
    export let to = '';
    export let disabled = false;
    export let size = 'md'; // 'sm' | 'md' | 'lg'

    const dispatch = createEventDispatcher();
    const emit = () => dispatch('change', { from, to });
</script>

<div class="dlabsos-daterange" class:sm={size === 'sm'} class:lg={size === 'lg'}>
    <input type="date" bind:value={from} max={to || undefined} {disabled} on:change={emit} aria-label={$tr('ui.dateRange.from')} />
    <span class="dlabsos-daterange-sep">→</span>
    <input type="date" bind:value={to} min={from || undefined} {disabled} on:change={emit} aria-label={$tr('ui.dateRange.to')} />
</div>

<style>
    @layer dlabsos.components {
    /* DateRangePicker — dua input tanggal. */
    .dlabsos-daterange { display: inline-flex; align-items: center; gap: var(--dlabsos-space-2); }
    .dlabsos-daterange.sm input {
        height: var(--dlabsos-control-h-sm);
        padding: 0 var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-sm);
    }
    .dlabsos-daterange.lg input {
        height: var(--dlabsos-control-h-lg);
        padding: 0 var(--dlabsos-space-4);
        font-size: var(--dlabsos-fs-lg);
    }
    .dlabsos-daterange-sep { color: var(--dlabsos-text-muted); }
    }
</style>
