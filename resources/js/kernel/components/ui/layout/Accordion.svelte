<!--
  Accordion — disclosure/collapsible tunggal (HTML <details> / Xcode disclosure).
  Membungkus atom .dlabsos-accordion*. `title` di header; isi via slot; bind:open.
  @dlabsos/ui.
-->
<script>
    import ChevronRight from '@lucide/svelte/icons/chevron-right';

    export let title = '';
    export let open = false;
</script>

<div class="dlabsos-accordion">
    <button class="dlabsos-accordion-header" type="button" aria-expanded={open} on:click={() => (open = !open)}>
        <span class="dlabsos-accordion-chevron" class:is-open={open}>
            <ChevronRight size={15} strokeWidth={2} />
        </span>
        <span>{title}</span>
    </button>
    {#if open}
        <div class="dlabsos-accordion-body"><slot /></div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dlabsos-accordion {
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            overflow: hidden;
        }
        .dlabsos-accordion-header {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
            width: 100%;
            padding: var(--dlabsos-space-3) var(--dlabsos-space-4);
            border: none;
            background: var(--dlabsos-panel-bg-muted);
            color: var(--dlabsos-text);
            cursor: pointer;
            font-size: var(--dlabsos-fs-md);
            font-weight: 600;
            text-align: left;
        }
        .dlabsos-accordion-chevron { transition: transform 0.15s; flex-shrink: 0; color: var(--dlabsos-text-muted); }
        .dlabsos-accordion-chevron.is-open { transform: rotate(90deg); }
        .dlabsos-accordion-body { padding: var(--dlabsos-space-4); font-size: var(--dlabsos-fs-sm); }
    }
</style>
