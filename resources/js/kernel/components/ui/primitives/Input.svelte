<!--
  Input — field teks satu baris. Look datang dari baseline native (:where(input…)
  di app.css) — komponen ini hanya menambah lebar penuh + varian invalid/sm lewat
  <style> scoped. `bind:value` two-way; `invalid` border danger; `size='sm'`
  mengecilkan. Event di-forward (input/change/keydown/focus/blur), atribut lain
  (name/required/autocomplete/inputmode/data-*) diteruskan via $$restProps —
  ini prasyarat semantik <form> native, jangan dihapus.

  `icon` (opsional) — string key (resolveIcon) atau komponen Lucide. Kalau diisi,
  input dibungkus atom `.dlabsos-input-icon` (app.css): input jadi telanjang,
  ring fokus pindah ke wrapper via :focus-within. Menyatukan pola "search pill"
  yang sebelumnya ditulis ulang per plugin. Tanpa `icon`, DOM persis seperti
  sebelumnya (tak ada wrapper) — nol regresi untuk konsumen lama.

  `variant='bare'` — tanpa border/latar, font mewarisi induk (judul dokumen yang
  disunting di tempat); fokus tetap terlihat lewat latar redup + outline.

  `bind:el` — elemen <input> itu sendiri (mis. jadi `keyTarget` ListBox). @dlabsos/ui.
-->
<script>
    import { resolveIcon } from '../../icons.js';

    export let value = '';
    export let type = 'text';
    export let placeholder = '';
    export let disabled = false;
    export let invalid = false;
    export let size = 'md'; // 'sm' | 'md' | 'lg'
    export let id = undefined;
    export let icon = null; // string key atau komponen Lucide
    export let variant = 'default'; // default | bare
    export let el = null;

    $: IconCmp = typeof icon === 'string' ? resolveIcon(icon) : icon;
</script>

{#if IconCmp}
    <div class="dlabsos-input-icon" class:sm={size === 'sm'} class:lg={size === 'lg'}>
        <svelte:component this={IconCmp} size={size === 'sm' ? 13 : size === 'lg' ? 16 : 14} strokeWidth={1.8} />
        <input
            {id}
            {type}
            {placeholder}
            {disabled}
            class:sm={size === 'sm'}
            class:lg={size === 'lg'}
            class:bare={variant === 'bare'}
            class:invalid
            {...$$restProps}
            bind:value
            bind:this={el}
            on:input
            on:change
            on:keydown
            on:focus
            on:blur
        />
    </div>
{:else}
    <input
        {id}
        {type}
        {placeholder}
        {disabled}
        class:sm={size === 'sm'}
        class:lg={size === 'lg'}
        class:bare={variant === 'bare'}
        class:invalid
        {...$$restProps}
        bind:value
        bind:this={el}
        on:input
        on:change
        on:keydown
        on:focus
        on:blur
    />
{/if}

<style>
    @layer dlabsos.components {
    input {
        width: 100%;
        box-sizing: border-box;
    }
    input.sm {
        height: var(--dlabsos-control-h-sm);
        padding: 0 var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-sm);
    }
    input.lg {
        height: var(--dlabsos-control-h-lg);
        padding: 0 var(--dlabsos-space-4);
        font-size: var(--dlabsos-fs-lg);
    }
    input.bare {
        border-color: transparent;
        background: transparent;
        box-shadow: none;
        font: inherit;
        color: inherit;
        padding-inline: var(--dlabsos-space-1);
    }
    input.bare:hover {
        background: var(--dlabsos-panel-bg-muted);
    }
    input.bare:focus-visible {
        background: var(--dlabsos-panel-bg-muted);
        outline: 1px solid var(--dlabsos-blue);
        box-shadow: none;
    }
    input.invalid {
        border-color: rgb(var(--dlabsos-danger-rgb) / 0.6);
    }
    }
</style>
