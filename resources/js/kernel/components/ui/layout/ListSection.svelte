<!-- ListSection: one group of <ListItem>s inside a scroller (typically <ListPane>) with a sticky `title` heading ("Previous 7 Days") and inset hairlines between items, hidden next to the selected one. Part of @dlabsos/ui. -->
<script>
    export let title = '';
</script>

<section class="dlabsos-list-section">
    {#if title}<h3 class="dlabsos-list-section-title">{title}</h3>{/if}
    <div class="dlabsos-list-section-items"><slot /></div>
</section>

<style>
    @layer dlabsos.components {
    .dlabsos-list-section + .dlabsos-list-section {
        margin-top: var(--dlabsos-space-4);
    }

    .dlabsos-list-section-title {
        position: sticky;
        top: 0;
        z-index: 1;
        margin: 0;
        padding: var(--dlabsos-space-3) var(--dlabsos-space-3) var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-lg);
        font-weight: var(--dlabsos-fw-bold);
        color: var(--dlabsos-text);
        background: var(--dlabsos-material-bar-bg);
        -webkit-backdrop-filter: var(--dlabsos-material-bar-filter);
        backdrop-filter: var(--dlabsos-material-bar-filter);
    }

    .dlabsos-list-section-items {
        display: flex;
        flex-direction: column;
    }

    .dlabsos-list-section-items > :global(.dlabsos-listitem) {
        position: relative;
    }

    .dlabsos-list-section-items > :global(.dlabsos-listitem + .dlabsos-listitem)::before {
        content: '';
        position: absolute;
        top: 0;
        left: var(--dlabsos-space-3);
        right: var(--dlabsos-space-3);
        height: 1px;
        background: var(--dlabsos-group-separator);
        pointer-events: none;
    }

    .dlabsos-list-section-items > :global(.dlabsos-listitem.is-selected)::before,
    .dlabsos-list-section-items > :global(.dlabsos-listitem.is-selected + .dlabsos-listitem)::before {
        display: none;
    }

    @media (prefers-reduced-transparency: reduce) {
        .dlabsos-list-section-title {
            background: var(--dlabsos-surface-strong);
            -webkit-backdrop-filter: none;
            backdrop-filter: none;
        }
    }
    }
</style>
