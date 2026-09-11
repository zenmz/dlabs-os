<!--
  Field — pembungkus label + kontrol + hint/error (pola form-row). Membungkus atom
  .dlabsos-field* (app.css). Taruh kontrol (Input/Select/dll) di slot default.
  `for` menyambungkan <label> ke id kontrol. @dlabsos/ui.
-->
<script>
    export let label = '';
    export let hint = '';
    export let error = '';
    export let required = false;
    export let forId = undefined; // dipetakan ke <label for>
</script>

<div class="dlabsos-field">
    {#if label || $$slots['label-end']}
        <label class="dlabsos-field-label" for={forId}>
            {label}{#if required}<span class="dlabsos-field-req">*</span>{/if}<slot name="label-end" />
        </label>
    {/if}
    <slot />
    {#if error}
        <span class="dlabsos-field-error">{error}</span>
    {:else if hint}
        <span class="dlabsos-field-hint">{hint}</span>
    {/if}
</div>
