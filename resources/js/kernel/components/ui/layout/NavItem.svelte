<!--
  NavItem — tombol navigasi di dalam <Sidebar>. `icon` boleh komponen Lucide
  langsung ATAU string key ikon (di-resolve via resolveIcon). Event klik
  di-forward ke parent (on:click). Label otomatis ellipsis kalau kepanjangan.
  Slot opsional `trailing` untuk badge/tag count di kanan. Bagian dari @dlabsos/ui.
-->
<script>
    import { resolveIcon } from '../../icons.js';

    export let icon = null;
    export let label = '';
    export let active = false;

    $: IconCmp = typeof icon === 'string' ? resolveIcon(icon) : icon;
</script>

<button class="dlabsos-nav-item" class:is-active={active} type="button" on:click>
    {#if IconCmp}<svelte:component this={IconCmp} size={15} strokeWidth={1.8} />{/if}
    <span class="dlabsos-nav-item-label">{label}</span>
    <slot name="trailing" />
</button>
