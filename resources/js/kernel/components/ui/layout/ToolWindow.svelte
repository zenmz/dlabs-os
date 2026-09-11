<!--
  ToolWindow — panel bertitel yang bisa dilipat (paradigma VS tool window / Xcode
  utility area). Membungkus atom .dlabsos-toolwindow*. `title` di header; slot
  `actions` untuk tombol kanan header; isi di slot default; bind:open. Docking/
  tab/float penuh (DockPanel) masih di roadmap. @dlabsos/ui.
-->
<script>
    import ChevronRight from '@lucide/svelte/icons/chevron-right';

    export let title = '';
    export let open = true;
</script>

<div class="dlabsos-toolwindow">
    <div class="dlabsos-toolwindow-header" class:is-collapsed={!open}>
        <button class="dlabsos-toolwindow-toggle" type="button" aria-expanded={open} on:click={() => (open = !open)}>
            <span class="dlabsos-toolwindow-chevron" class:is-open={open}><ChevronRight size={14} strokeWidth={2} /></span>
        </button>
        <span class="dlabsos-toolwindow-title">{title}</span>
        <slot name="actions" />
    </div>
    {#if open}
        <div class="dlabsos-toolwindow-body"><slot /></div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        /* ToolWindow — panel titel collapsible ala VS tool window. */
        .dlabsos-toolwindow {
            display: flex;
            flex-direction: column;
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            overflow: hidden;
            background: var(--dlabsos-panel-bg);
        }
        .dlabsos-toolwindow-header {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            background: var(--dlabsos-panel-bg-muted);
            border-bottom: 1px solid var(--dlabsos-divider);
            font-size: var(--dlabsos-fs-xs);
            font-weight: 700;
            text-transform: uppercase;
            letter-spacing: 0.04em;
            color: var(--dlabsos-text-muted);
        }
        .dlabsos-toolwindow-header.is-collapsed { border-bottom: none; }
        .dlabsos-toolwindow-toggle {
            display: inline-flex; border: none; background: transparent; padding: 0;
            color: var(--dlabsos-text-muted); cursor: pointer;
        }
        .dlabsos-toolwindow-chevron { transition: transform 0.15s; }
        .dlabsos-toolwindow-chevron.is-open { transform: rotate(90deg); }
        .dlabsos-toolwindow-title { flex: 1; }
        .dlabsos-toolwindow-body { padding: var(--dlabsos-space-3); font-size: var(--dlabsos-fs-sm); }
    }
</style>
