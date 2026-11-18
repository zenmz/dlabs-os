<!--
  Button — aksi utama. SATU-SATUNYA sumber gaya tombol di design system (native
  <button> sengaja dibiarkan netral — lihat app.css). `variant` memilih gaya
  (primary/secondary/ghost/danger/danger-outline/warn/dashed), `size='sm'`
  mengecilkan, `iconOnly` membuat tombol ikon persegi, `icon` (komponen Lucide
  atau string key) dirender di depan label, `loading` menampilkan spinner &
  men-disable, `wrap` mengizinkan teks multiline (default false / inline nowrap),
  `pressed` (true/false) menjadikannya tombol toggle ber-`aria-pressed`, dan
  `as='span'` wajib dipakai di slot `trigger` DropdownMenu/Popover (pemicu bits-ui
  sudah berupa <button>; tombol di dalam tombol tidak sah).
  Atribut lain (title/aria-label/…) diteruskan via $$restProps;
  klik di-forward (on:click). Bagian dari @dlabsos/ui.

  CATATAN: varian dipasang lewat direktif class: eksplisit (bukan string
  interpolasi) supaya Svelte tidak memangkas selektor scoped sebagai "tak
  terpakai". Style di <style> scoped — tak ada lagi .dlabsos-btn* global.
-->
<script>
    import { resolveIcon } from '../../icons.js';
    import Spinner from '../feedback/Spinner.svelte';

    export let variant = 'default'; // default|primary|secondary|ghost|danger|danger-outline|warn|dashed
    export let size = 'md'; // 'sm' | 'md' | 'lg' (null diperlakukan sebagai 'md')
    export let icon = null;
    export let iconOnly = false;
    export let type = 'button';
    export let disabled = false;
    export let loading = false;
    export let wrap = false; // default false (inline/nowrap); set true atau class .wrap / .whitespace-normal untuk multiline
    export let pressed = undefined; // undefined | true | false
    export let as = 'button'; // 'button' | 'span'

    // Passthrough class untuk layout dari pemanggil (mis. margin/width). Digabung,
    // BUKAN menimpa .dlabsos-btn. Karena tombol dirender di komponen ini, aturan
    // scoped induk yang menata class ini harus pakai :global(...).
    let klass = '';
    export { klass as class };

    $: IconCmp = typeof icon === 'string' ? resolveIcon(icon) : icon;
</script>

{#if as === 'span'}
    <span
        class="dlabsos-btn {klass}"
        class:primary={variant === 'primary'}
        class:secondary={variant === 'secondary'}
        class:ghost={variant === 'ghost'}
        class:danger={variant === 'danger'}
        class:danger-outline={variant === 'danger-outline'}
        class:warn={variant === 'warn'}
        class:dashed={variant === 'dashed'}
        class:icon-only={iconOnly}
        class:sm={size === 'sm'}
        class:lg={size === 'lg'}
        class:wrap={wrap}
        class:is-pressed={pressed === true}
        class:is-disabled={disabled || loading}
        {...$$restProps}
    >
        {#if loading}
            <Spinner size={size === 'sm' ? 12 : size === 'lg' ? 16 : 14} />
        {:else if IconCmp}
            <svelte:component this={IconCmp} size={size === 'sm' ? 13 : size === 'lg' ? 17 : 15} strokeWidth={1.8} />
        {/if}
        <slot />
    </span>
{:else}
    <button
        class="dlabsos-btn {klass}"
        class:primary={variant === 'primary'}
        class:secondary={variant === 'secondary'}
        class:ghost={variant === 'ghost'}
        class:danger={variant === 'danger'}
        class:danger-outline={variant === 'danger-outline'}
        class:warn={variant === 'warn'}
        class:dashed={variant === 'dashed'}
        class:icon-only={iconOnly}
        class:sm={size === 'sm'}
        class:lg={size === 'lg'}
        class:wrap={wrap}
        class:is-pressed={pressed === true}
        {type}
        disabled={disabled || loading}
        aria-pressed={pressed === undefined ? undefined : !!pressed}
        {...$$restProps}
        on:click
        on:mousedown
        on:dblclick
        on:mouseenter
        on:mouseleave
        on:focus
        on:blur
    >
        {#if loading}
            <Spinner size={size === 'sm' ? 12 : size === 'lg' ? 16 : 14} />
        {:else if IconCmp}
            <svelte:component this={IconCmp} size={size === 'sm' ? 13 : size === 'lg' ? 17 : 15} strokeWidth={1.8} />
        {/if}
        <slot />
    </button>
{/if}

<style>
    @layer dlabsos.components {
    .dlabsos-btn {
        box-sizing: border-box;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: var(--dlabsos-space-2);
        height: var(--dlabsos-control-h-md);
        white-space: nowrap;
        flex-shrink: 0;
        border: 1px solid var(--dlabsos-panel-border);
        background: var(--dlabsos-panel-bg);
        color: var(--dlabsos-text);
        border-radius: var(--dlabsos-radius-md);
        padding: 0 var(--dlabsos-space-3);
        cursor: pointer;
        font-size: var(--dlabsos-fs-md);
        line-height: 1.25;
        font-family: inherit;
    }

    .wrap {
        white-space: normal;
    }

    .dlabsos-btn:disabled,
    .dlabsos-btn.is-disabled {
        opacity: 0.5;
        cursor: not-allowed;
    }

    .is-pressed {
        background: rgb(var(--dlabsos-blue-rgb) / 0.14);
        color: var(--dlabsos-blue);
    }

    .primary {
        border-color: rgb(var(--dlabsos-blue-rgb) / 0.4);
        background: var(--dlabsos-blue);
        color: var(--dlabsos-text-on-accent);
    }

    .secondary {
        border-color: var(--dlabsos-panel-border);
        background: var(--dlabsos-panel-bg-muted);
        color: var(--dlabsos-text);
    }

    .ghost {
        border-color: transparent;
        background: transparent;
        color: var(--dlabsos-text-muted);
    }

    .danger {
        border-color: rgb(var(--dlabsos-danger-rgb) / 0.4);
        background: var(--dlabsos-danger);
        color: var(--dlabsos-text-on-accent);
    }

    /* Danger versi outline (transparan) — beda dari .danger yang solid. */
    .danger-outline {
        border-color: rgb(var(--dlabsos-danger-rgb) / 0.3);
        background: transparent;
        color: var(--dlabsos-danger);
    }

    .warn {
        border-color: rgb(var(--dlabsos-warn-rgb) / 0.4);
        background: var(--dlabsos-warn);
        color: var(--dlabsos-text-on-accent);
    }

    /* Tombol "tambah" bergaris putus-putus. */
    .dashed {
        border-style: dashed;
        border-color: var(--dlabsos-panel-border);
        background: transparent;
        color: var(--dlabsos-text-muted);
    }

    /* Tombol ikon persegi (padding 0, ukuran ikut skala kontrol). */
    .icon-only {
        padding: 0;
        width: var(--dlabsos-control-h-md);
        height: var(--dlabsos-control-h-md);
    }

    .sm {
        height: var(--dlabsos-control-h-sm);
        padding: 0 var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-sm);
    }
    .sm.icon-only {
        padding: 0;
        width: var(--dlabsos-control-h-sm);
        height: var(--dlabsos-control-h-sm);
    }

    .lg {
        height: var(--dlabsos-control-h-lg);
        padding: 0 var(--dlabsos-space-4);
        font-size: var(--dlabsos-fs-lg);
    }
    .lg.icon-only {
        padding: 0;
        width: var(--dlabsos-control-h-lg);
        height: var(--dlabsos-control-h-lg);
    }
    }
</style>
