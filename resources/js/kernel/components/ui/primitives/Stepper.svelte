<!--
  Stepper — input angka dengan tombol −/+. Komposisi .dlabsos-btn-icon +
  .dlabsos-stepper (app.css). `bind:value` di-clamp ke [min,max]. @dlabsos/ui.
-->
<script>
    import Minus from '@lucide/svelte/icons/minus';
    import Plus from '@lucide/svelte/icons/plus';
    import Button from './Button.svelte';

    export let value = 0;
    export let min = -Infinity;
    export let max = Infinity;
    export let step = 1;
    export let disabled = false;

    const clamp = (n) => Math.min(max, Math.max(min, n));
    function bump(dir) {
        value = clamp(Number(value) + dir * step);
    }
    function onInput(e) {
        const n = Number(e.currentTarget.value);
        if (!Number.isNaN(n)) value = clamp(n);
    }
</script>

<div class="dlabsos-stepper">
    <Button iconOnly size="sm" type="button" {disabled} on:click={() => bump(-1)} aria-label="Kurangi">
        <Minus size={13} strokeWidth={2} />
    </Button>
    <input type="number" {min} {max} {step} {disabled} value={value} on:input={onInput} />
    <Button iconOnly size="sm" type="button" {disabled} on:click={() => bump(1)} aria-label="Tambah">
        <Plus size={13} strokeWidth={2} />
    </Button>
</div>

<style>
    @layer dlabsos.components {
    /* Stepper (numeric ±) — komposisi tombol ikon + input tengah. */
    .dlabsos-stepper { display: inline-flex; align-items: center; gap: var(--dlabsos-space-1); }
    .dlabsos-stepper input {
        width: 3.5rem;
        text-align: center;
        background: var(--dlabsos-input-bg);
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-sm);
        padding: var(--dlabsos-space-1) var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-md);
        color: var(--dlabsos-text);
    }
    }
</style>
