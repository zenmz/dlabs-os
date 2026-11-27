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
    export let size = 'md'; // 'sm' | 'md' | 'lg'
    export let variant = 'default'; // 'default' | 'glass' | 'pill'
    export let id = undefined;

    $: normalized = options.map((o) =>
        typeof o === 'object' && o !== null ? { value: o.value, label: o.label ?? o.value } : { value: o, label: String(o) }
    );
</script>

<select
    {id}
    {disabled}
    class:sm={size === 'sm'}
    class:lg={size === 'lg'}
    class:is-glass={variant === 'glass'}
    class:is-pill={variant === 'pill'}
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
        height: var(--dlabsos-control-h-sm);
        padding-block: 0;
        padding-inline-start: var(--dlabsos-space-2);
        padding-inline-end: 1.75rem;
        font-size: var(--dlabsos-fs-sm);
    }
    select.lg {
        height: var(--dlabsos-control-h-lg);
        padding-block: 0;
        padding-inline-start: var(--dlabsos-space-4);
        padding-inline-end: 2rem;
        font-size: var(--dlabsos-fs-lg);
    }
    select.invalid {
        border-color: rgb(var(--dlabsos-danger-rgb) / 0.6);
    }
    }
</style>
