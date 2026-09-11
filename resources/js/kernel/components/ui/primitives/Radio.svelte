<!--
  Radio — tombol radio + label. Membungkus atom .dlabsos-check (app.css). Pakai
  `bind:group` bersama `value` seperti radio native Svelte. @dlabsos/ui.
-->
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
    /* Wrapper label sebaris; accent-color kontrol dari baseline native. */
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
