<!--
  Stepper — input angka dengan tombol −/+. Komposisi .dlabsos-btn-icon +
  .dlabsos-stepper (app.css). `bind:value` di-clamp ke [min,max]. @dlabsos/ui.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import Minus from '@lucide/svelte/icons/minus';
    import Plus from '@lucide/svelte/icons/plus';
    import Button from './Button.svelte';

    export let value = 0;
    export let min = -Infinity;
    export let max = Infinity;
    export let step = 1;
    export let disabled = false;
    export let size = 'md'; // 'sm' | 'md' | 'lg'

    const clamp = (n) => Math.min(max, Math.max(min, n));
    function bump(dir) {
        value = clamp(Number(value) + dir * step);
    }
    function onInput(e) {
        const n = Number(e.currentTarget.value);
        if (!Number.isNaN(n)) value = clamp(n);
    }
</script>

<div class="dlabsos-stepper" class:sm={size === 'sm'} class:lg={size === 'lg'}>
    <Button iconOnly {size} type="button" {disabled} on:click={() => bump(-1)} aria-label={$tr('ui.stepper.decrease')}>
        <Minus size={size === 'sm' ? 12 : size === 'lg' ? 15 : 13} strokeWidth={2} />
    </Button>
    <input type="number" {min} {max} {step} {disabled} value={value} on:input={onInput} />
    <Button iconOnly {size} type="button" {disabled} on:click={() => bump(1)} aria-label={$tr('ui.stepper.increase')}>
        <Plus size={size === 'sm' ? 12 : size === 'lg' ? 15 : 13} strokeWidth={2} />
    </Button>
</div>

<style>
    @layer dlabsos.components {
    /* Stepper (numeric ±) — komposisi tombol ikon + input tengah. */
    .dlabsos-stepper { display: inline-flex; align-items: center; gap: var(--dlabsos-space-1); }
    .dlabsos-stepper input {
        box-sizing: border-box;
        width: 3.5rem;
        height: var(--dlabsos-control-h-md);
        text-align: center;
        background: var(--dlabsos-input-bg);
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-md);
        padding: 0 var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-md);
        color: var(--dlabsos-text);
    }
    .dlabsos-stepper.sm input {
        height: var(--dlabsos-control-h-sm);
        font-size: var(--dlabsos-fs-sm);
    }
    .dlabsos-stepper.lg input {
        height: var(--dlabsos-control-h-lg);
        font-size: var(--dlabsos-fs-lg);
    }
    }
</style>
