<!--
  Select — dropdown pilihan. Membungkus atom .dlabsos-select (app.css). `options`
  = array string ATAU array { value, label }. `placeholder` jadi opsi kosong non-
  pilihable di depan. `bind:value`. `size='sm'` mengecilkan (sejajar Input) — prop
  eksplisit, BUKAN `size` HTML native (jumlah baris), jadi tak bocor lewat
  $$restProps sebagai atribut `size` yang salah makna. Event change/keydown
  di-forward, atribut lain via $$restProps (mis. `name`, `data-autofocus`).
  @dlabsos/ui.
-->
<script>
    export let value = '';
    export let options = [];
    export let placeholder = '';
    export let disabled = false;
    export let invalid = false;
    export let size = null; // null | 'sm'
    export let id = undefined;

    $: normalized = options.map((o) =>
        typeof o === 'object' && o !== null ? { value: o.value, label: o.label ?? o.value } : { value: o, label: String(o) }
    );
</script>

<select
    {id}
    {disabled}
    class:sm={size === 'sm'}
    class:invalid
    {...$$restProps}
    bind:value
    on:change
    on:keydown
>
    {#if placeholder}
        <option value="" disabled selected={!value}>{placeholder}</option>
    {/if}
    {#each normalized as opt}
        <option value={opt.value}>{opt.label}</option>
    {/each}
</select>

<style>
    @layer dlabsos.components {
    select {
        width: 100%;
        box-sizing: border-box;
    }
    select.sm {
        padding: var(--dlabsos-space-1) var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-sm);
    }
    select.invalid {
        border-color: rgb(var(--dlabsos-danger-rgb) / 0.6);
    }
    }
</style>
