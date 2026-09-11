<!--
  WindowFooterItems — satu sisi (kiri/kanan) isi footer window. INTERNAL WindowChrome,
  sengaja TIDAK diekspor di ui/index.js: plugin mengisi footer lewat
  `ctx.window.setStatus()`, bukan dengan merender komponen ini sendiri.

  Dipecah dari WindowChrome semata supaya markup item tidak ditulis dua kali (kiri &
  kanan identik, cuma perataannya beda) — Svelte melarang {#snippet} berdampingan
  dengan <slot />, dan WindowChrome wajib mempertahankan <slot /> untuk body window.

  Item = data polos dari windowChromeStore: { text, tone?, icon?, title?, onClick?, spinner? }.
-->
<script>
    import { ICONS } from '../../icons.js';
    import Spinner from '../feedback/Spinner.svelte';

    export let items = [];

    // Ikon dirujuk dengan NAMA lewat registry kernel. Sengaja TIDAK memakai
    // resolveIcon() yang jatuh ke ikon window generik — nama yang salah lebih baik
    // tak menggambar apa pun daripada memasang ikon acak di chrome.
    const iconOf = (key) => (key ? ICONS[key] ?? null : null);
</script>

{#each items as item}
    {@const Icon = iconOf(item.icon)}
    {#if item.onClick}
        <button class="dlabsos-window-footer-item is-action" data-tone={item.tone ?? null} title={item.title ?? null} on:click={item.onClick}>
            {#if item.spinner}<Spinner size={11} />{:else if Icon}<Icon size={12} strokeWidth={1.8} />{/if}
            {item.text ?? ''}
        </button>
    {:else}
        <span class="dlabsos-window-footer-item" data-tone={item.tone ?? null} title={item.title ?? null}>
            {#if item.spinner}<Spinner size={11} />{:else if Icon}<Icon size={12} strokeWidth={1.8} />{/if}
            {item.text ?? ''}
        </span>
    {/if}
{/each}

<style>
    .dlabsos-window-footer-item {
        display: inline-flex;
        align-items: center;
        gap: 0.3rem;
        padding: 0;
        border: none;
        background: transparent;
        /* `color: inherit` penting: warna `state` (done/failed) diset di footer
           induk dan harus menurun ke item yang tidak punya tone sendiri. */
        color: inherit;
        font: inherit;
        white-space: nowrap;
    }

    .dlabsos-window-footer-item.is-action {
        padding: 0.1rem 0.35rem;
        /* Margin negatif mengimbangi padding di atas supaya item yang bisa diklik
           tidak tampak lebih tinggi/renggang dari tetangganya yang teks biasa. */
        margin: -0.1rem -0.35rem;
        border-radius: var(--dlabsos-radius-sm);
        cursor: pointer;
    }

    .dlabsos-window-footer-item.is-action:hover {
        background: var(--dlabsos-surface-hover);
    }

    .dlabsos-window-footer-item[data-tone='dim'] { color: var(--dlabsos-text-dim); }
    .dlabsos-window-footer-item[data-tone='muted'] { color: var(--dlabsos-text-muted); }
    .dlabsos-window-footer-item[data-tone='warn'] { color: var(--dlabsos-warn); }
    .dlabsos-window-footer-item[data-tone='danger'] { color: var(--dlabsos-danger); }
    .dlabsos-window-footer-item[data-tone='success'] { color: var(--dlabsos-green); }
</style>
