<!--
  Toaster — global macOS-style toast stack (top-right: stacks, expands on hover, per-item close button).
  Wraps svelte-sonner with colours/border/radius/font overridden to --dlabsos-* tokens. Render once at
  the app root; trigger via toastStore/ctx.ui.toast(). Bind `theme` to the active theme. @dlabsos/ui.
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
    /* Override Sonner tokens (v1 uses CSS vars on [data-sonner-toaster]) to our design system. Global because Sonner portals <Toaster> to document.body. */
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
    /* Left accent + icon colour per type (Sonner sets data-type on the toast element). */
    :global([data-sonner-toast][data-type='success']) { border-left-color: var(--dlabsos-green); }
    :global([data-sonner-toast][data-type='success'] [data-icon]) { color: var(--dlabsos-green); }
    :global([data-sonner-toast][data-type='error']) { border-left-color: var(--dlabsos-danger); }
    :global([data-sonner-toast][data-type='error'] [data-icon]) { color: var(--dlabsos-danger); }
    :global([data-sonner-toast][data-type='warning']) { border-left-color: var(--dlabsos-warn); }
    :global([data-sonner-toast][data-type='warning'] [data-icon]) { color: var(--dlabsos-warn); }
    :global([data-sonner-toast][data-type='info']) { border-left-color: var(--dlabsos-blue); }
    :global([data-sonner-toast][data-type='info'] [data-icon]) { color: var(--dlabsos-blue); }
    /* Close button follows tokens. */
    :global([data-sonner-toast] [data-close-button]) {
        background: var(--dlabsos-panel-bg);
        border-color: var(--dlabsos-panel-border);
        color: var(--dlabsos-text-muted);
    }
</style>
