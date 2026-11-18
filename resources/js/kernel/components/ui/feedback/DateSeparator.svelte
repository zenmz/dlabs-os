<!--
  DateSeparator — penanda hari di transkrip/linimasa ("Hari Ini", "12 Mei 2026").
  `label` teks; slot default untuk isi kustom. Pasangan MessageBubble. @dlabsos/ui.
-->
<script>
    export let label = '';
</script>

<div class="dlabsos-datesep" role="separator" aria-label={label || undefined}>
    <span class="dlabsos-datesep-pill"><slot>{label}</slot></span>
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-datesep {
        display: flex;
        justify-content: center;
        padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
    }
    .dlabsos-datesep-pill {
        padding: 0.125rem var(--dlabsos-space-3);
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-panel-bg-muted-solid);
        border: 1px solid var(--dlabsos-panel-border);
        color: var(--dlabsos-text-muted);
        font-size: var(--dlabsos-fs-xs);
        font-weight: var(--dlabsos-fw-medium);
    }
    }
</style>
