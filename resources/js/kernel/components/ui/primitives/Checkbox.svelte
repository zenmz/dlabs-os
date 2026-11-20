<!--
  Checkbox — checkbox + label. Wraps the .dlabsos-check atom (app.css).
  `bind:checked`; `indeterminate` for partial state. @dlabsos/ui.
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
    <input {id} type="checkbox" {disabled} bind:this={el} bind:checked on:change />
    {#if label}<span>{label}</span>{:else}<slot />{/if}
</label>

<style>
    @layer dlabsos.components {
        /* Inline label wrapper; control accent-color comes from the native baseline. */
    label {
        display: inline-flex;
        align-items: center;
        gap: var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-md);
        color: var(--dlabsos-text);
        cursor: pointer;
    }
    label input {
        width: 0.9rem;
        height: 0.9rem;
        cursor: pointer;
    }
    label.is-disabled {
        opacity: 0.5;
        cursor: not-allowed;
    }
    }
</style>
