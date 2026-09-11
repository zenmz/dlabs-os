<!--
  Alert — banner inline (info/success/warn/danger). Membungkus atom .dlabsos-alert*.
  Ikon default mengikuti variant; `title` opsional; isi via slot. @dlabsos/ui.
-->
<script>
    import Info from '@lucide/svelte/icons/info';
    import CircleCheck from '@lucide/svelte/icons/circle-check';
    import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
    import CircleX from '@lucide/svelte/icons/circle-x';

    export let variant = 'info'; // info | success | warn | danger
    export let title = '';

    const ICONS = { info: Info, success: CircleCheck, warn: TriangleAlert, danger: CircleX };
    $: IconCmp = ICONS[variant] ?? Info;
</script>

<div
    class="dlabsos-alert"
    class:is-info={variant === 'info'}
    class:is-success={variant === 'success'}
    class:is-warn={variant === 'warn'}
    class:is-danger={variant === 'danger'}
    role="alert"
>
    <span class="dlabsos-alert-icon"><svelte:component this={IconCmp} size={16} strokeWidth={1.9} /></span>
    <div class="dlabsos-alert-body">
        {#if title}<div class="dlabsos-alert-title">{title}</div>{/if}
        <slot />
    </div>
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-alert {
        display: flex;
        align-items: flex-start;
        gap: var(--dlabsos-space-2);
        padding: var(--dlabsos-space-3) var(--dlabsos-space-4);
        border-radius: var(--dlabsos-radius-md);
        border: 1px solid var(--dlabsos-panel-border);
        background: var(--dlabsos-panel-bg-muted);
        color: var(--dlabsos-text);
        font-size: var(--dlabsos-fs-sm);
    }
    .dlabsos-alert-icon { flex-shrink: 0; margin-top: 0.05rem; }
    .dlabsos-alert-body { flex: 1; min-width: 0; }
    .dlabsos-alert-title { font-weight: 600; margin-bottom: 0.15rem; }
    .dlabsos-alert.is-info { border-color: rgb(var(--dlabsos-blue-rgb) / 0.4); background: rgb(var(--dlabsos-blue-rgb) / 0.1); }
    .dlabsos-alert.is-info .dlabsos-alert-icon { color: var(--dlabsos-blue); }
    .dlabsos-alert.is-success { border-color: rgb(var(--dlabsos-green-rgb) / 0.4); background: rgb(var(--dlabsos-green-rgb) / 0.1); }
    .dlabsos-alert.is-success .dlabsos-alert-icon { color: var(--dlabsos-green); }
    .dlabsos-alert.is-warn { border-color: rgb(var(--dlabsos-warn-rgb) / 0.4); background: rgb(var(--dlabsos-warn-rgb) / 0.1); }
    .dlabsos-alert.is-warn .dlabsos-alert-icon { color: var(--dlabsos-warn); }
    .dlabsos-alert.is-danger { border-color: rgb(var(--dlabsos-danger-rgb) / 0.4); background: rgb(var(--dlabsos-danger-rgb) / 0.1); }
    .dlabsos-alert.is-danger .dlabsos-alert-icon { color: var(--dlabsos-danger); }
    }
</style>
