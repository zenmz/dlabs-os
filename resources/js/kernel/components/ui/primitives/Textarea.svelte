<!--
  Textarea — field teks multi-baris. Membungkus atom .dlabsos-textarea (app.css).
  `bind:value`; `rows` tinggi awal; `invalid` border danger. Event di-forward
  (input/change/keydown/focus/blur), atribut lain (name/required/data-*) via
  $$restProps. Enter di sini SENGAJA newline — submit lewat Cmd/Ctrl+Enter yang
  ditangani shell dialog (Modal). @dlabsos/ui.
-->
<script>
    export let value = '';
    export let rows = 4;
    export let placeholder = '';
    export let disabled = false;
    export let invalid = false;
    export let id = undefined;
</script>

<textarea
    {id}
    {rows}
    {placeholder}
    {disabled}
    class:invalid
    {...$$restProps}
    bind:value
    on:input
    on:change
    on:keydown
    on:focus
    on:blur
></textarea>

<style>
    @layer dlabsos.components {
    textarea {
        width: 100%;
        box-sizing: border-box;
    }
    textarea.invalid {
        border-color: rgb(var(--dlabsos-danger-rgb) / 0.6);
    }
    }
</style>
