<!--
  DateRangePicker — pilih rentang tanggal (dari–sampai) dengan dua <input type=date>
  native (andal, tanpa dependency kalender berat). Membungkus atom .dlabsos-daterange.
  Saling membatasi: `to` tak boleh sebelum `from`. bind:from / bind:to. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';

    export let from = '';
    export let to = '';
    export let disabled = false;

    const dispatch = createEventDispatcher();
    const emit = () => dispatch('change', { from, to });
</script>

<div class="dlabsos-daterange">
    <input type="date" bind:value={from} max={to || undefined} {disabled} on:change={emit} aria-label="Dari" />
    <span class="dlabsos-daterange-sep">→</span>
    <input type="date" bind:value={to} min={from || undefined} {disabled} on:change={emit} aria-label="Sampai" />
</div>

<style>
    @layer dlabsos.components {
    /* DateRangePicker — dua input tanggal. */
    .dlabsos-daterange { display: inline-flex; align-items: center; gap: var(--dlabsos-space-2); }
    .dlabsos-daterange-sep { color: var(--dlabsos-text-muted); }
    }
</style>
