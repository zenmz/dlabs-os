<!--
  Toaster — stack notifikasi toast global ala macOS (pojok kanan atas: menumpuk,
  expand saat hover, tombol tutup per-item). Membungkus svelte-sonner tapi dengan
  warna/border/radius/font di-override ke token --dlabsos-* (bukan tampilan default
  Sonner). Render sekali di root aplikasi; picu lewat toastStore/ctx.ui.toast().
  `theme` sebaiknya diikat ke tema aktif (light/dark). @dlabsos/ui.
-->
<script>
    import { Toaster as SonnerToaster } from 'svelte-sonner';

    export let theme = 'light';
    export let position = 'top-right';
    export let closeButton = true;
    export let expand = false;
    export let visibleToasts = 4;
    export let offset = '1rem';
    export let gap = 8;
</script>

<SonnerToaster {position} {theme} {closeButton} {expand} {visibleToasts} {offset} {gap} />

<style>
    /* Override token Sonner (v1 pakai CSS var di [data-sonner-toaster]) ke desain
       system kita. Global karena Sonner mem-portal <Toaster> ke document.body. */
    :global([data-sonner-toaster]) {
        --normal-bg: var(--dlabsos-panel-bg);
        --normal-border: var(--dlabsos-panel-border);
        --normal-text: var(--dlabsos-text);
        --border-radius: var(--dlabsos-radius-md);
        font-family: var(--font-sans);
    }
    :global([data-sonner-toast]) {
        box-shadow: var(--dlabsos-shadow-lg);
        border-left-width: 3px;
    }
    :global([data-sonner-toast] [data-description]) {
        color: var(--dlabsos-text-muted);
        font-size: var(--dlabsos-fs-sm);
    }
    /* Aksen kiri + warna ikon per tipe (Sonner set data-type di elemen toast). */
    :global([data-sonner-toast][data-type='success']) { border-left-color: var(--dlabsos-green); }
    :global([data-sonner-toast][data-type='success'] [data-icon]) { color: var(--dlabsos-green); }
    :global([data-sonner-toast][data-type='error']) { border-left-color: var(--dlabsos-danger); }
    :global([data-sonner-toast][data-type='error'] [data-icon]) { color: var(--dlabsos-danger); }
    :global([data-sonner-toast][data-type='warning']) { border-left-color: var(--dlabsos-warn); }
    :global([data-sonner-toast][data-type='warning'] [data-icon]) { color: var(--dlabsos-warn); }
    :global([data-sonner-toast][data-type='info']) { border-left-color: var(--dlabsos-blue); }
    :global([data-sonner-toast][data-type='info'] [data-icon]) { color: var(--dlabsos-blue); }
    /* Tombol tutup ikut token. */
    :global([data-sonner-toast] [data-close-button]) {
        background: var(--dlabsos-panel-bg);
        border-color: var(--dlabsos-panel-border);
        color: var(--dlabsos-text-muted);
    }
</style>
