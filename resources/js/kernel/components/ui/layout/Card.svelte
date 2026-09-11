<!--
  Card — permukaan solid ber-border. Membungkus atom .dlabsos-card* (app.css).
  `title` mengisi header default; slot `header`/`footer` opsional override;
  `flush` menghapus padding body (mis. untuk <Table> penuh). @dlabsos/ui.
-->
<script>
    export let title = '';
    export let flush = false;
</script>

<div class="dlabsos-card">
    {#if $$slots.header}
        <div class="dlabsos-card-header"><slot name="header" /></div>
    {:else if title}
        <div class="dlabsos-card-header">{title}</div>
    {/if}
    <div class="dlabsos-card-body" class:is-flush={flush}><slot /></div>
    {#if $$slots.footer}
        <div class="dlabsos-card-footer"><slot name="footer" /></div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dlabsos-card {
            background: var(--dlabsos-panel-bg);
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            box-shadow: var(--dlabsos-shadow-sm);
            overflow: hidden;
        }
        .dlabsos-card-header {
            padding: var(--dlabsos-space-3) var(--dlabsos-space-4);
            border-bottom: 1px solid var(--dlabsos-divider);
            font-weight: 600;
            font-size: var(--dlabsos-fs-md);
        }
        .dlabsos-card-body { padding: var(--dlabsos-space-4); }
        .dlabsos-card-body.is-flush { padding: 0; }
        .dlabsos-card-footer {
            padding: var(--dlabsos-space-3) var(--dlabsos-space-4);
            border-top: 1px solid var(--dlabsos-divider);
            background: var(--dlabsos-panel-bg-muted);
        }
    }
</style>
