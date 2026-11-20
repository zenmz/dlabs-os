<!-- Radio: radio button + label wrapping the .dlabsos-check atom (app.css); use `bind:group` with `value` like a native Svelte radio. @dlabsos/ui. -->
<script>
    export let group = undefined;
    export let value = undefined;
    export let label = '';
    export let disabled = false;
    export let id = undefined;
</script>

<label class:is-disabled={disabled}>
    <input {id} type="radio" {value} {disabled} bind:group on:change />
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
