<!--
  Checkbox — checkbox + label. Wraps the .dlabsos-check atom (app.css).
  `bind:checked`; `indeterminate` for partial state; extra attributes (aria-label, name) go to the input. @dlabsos/ui.
-->
<script>
    export let checked = false;
    export let label = '';
    export let indeterminate = false;
    export let disabled = false;
    export let id = undefined;

    let el;
    $: if (el) el.indeterminate = indeterminate;
</script>

<label class:is-disabled={disabled}>
    <input {id} type="checkbox" {disabled} {...$$restProps} bind:this={el} bind:checked on:change />
    {#if label}<span>{label}</span>{:else}<slot />{/if}
</label>

<style>
    @layer dlabsos.components {
        /* Inline label wrapper; the box look comes from the native baseline. */
    label {
        display: inline-flex;
        align-items: center;
        gap: var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-body);
        color: var(--dlabsos-text);
        cursor: pointer;
    }
    label input {
        cursor: pointer;
    }
    label.is-disabled {
        opacity: 0.5;
        cursor: not-allowed;
    }
    }
</style>
