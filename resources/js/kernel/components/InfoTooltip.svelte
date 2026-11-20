<script>
    // Shared core UI (imported across plugins) on bits-ui Tooltip, so positioning and accessibility aren't hand-written.
    import { Tooltip } from 'bits-ui';
    import CircleHelp from '@lucide/svelte/icons/circle-help';

    export let text = '';
</script>

<Tooltip.Provider delayDuration={200}>
    <Tooltip.Root>
        <Tooltip.Trigger class="dl-info-tip-trigger">
            <CircleHelp size={13} strokeWidth={2} />
        </Tooltip.Trigger>
        <Tooltip.Portal>
            <Tooltip.Content class="dl-info-tip-content" sideOffset={6}>
                {text}
            </Tooltip.Content>
        </Tooltip.Portal>
    </Tooltip.Root>
</Tooltip.Provider>

<style>
    :global(.dl-info-tip-trigger) {
        display: inline-flex;
        align-items: center;
        margin-left: 0.3rem;
        border: none;
        background: transparent;
        padding: 0;
        color: var(--dlabsos-text-muted);
        cursor: help;
        vertical-align: middle;
    }

    :global(.dl-info-tip-trigger:hover) {
        color: var(--dlabsos-text);
    }

    :global(.dl-info-tip-content) {
        background: var(--dlabsos-panel-bg);
        color: var(--dlabsos-text);
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-md);
        padding: 0.35rem 0.55rem;
        font-size: 0.68rem;
        font-weight: 400;
        text-transform: none;
        letter-spacing: normal;
        line-height: 1.35;
        max-width: 14rem;
        box-shadow: 0 4px 12px rgb(0 0 0 / 0.2);
        /* Content is portaled to <body> and compared directly against any Modal overlay (e.g. Settings zIndex={2100}), so it must exceed the highest modal z-index. */
        z-index: 9999;
    }
</style>
