<!-- Popover: non-modal floating panel anchored to a trigger (unlike Menu and modal Dialog). Built on bits-ui (a11y, positioning, click-outside, body portal and collision detection for free, never clipped by ancestor overflow). Trigger in slot `trigger`, content in the default slot. bind:open, side, align. @dlabsos/ui. -->
<script>
    import { Popover } from 'bits-ui';

    export let open = false;
    export let side = 'bottom'; // top | right | bottom | left
    export let align = 'center'; // start | center | end
</script>

<Popover.Root bind:open>
    <Popover.Trigger class="dlabsos-popover-trigger">
        <slot name="trigger" />
    </Popover.Trigger>
    <Popover.Portal>
        <Popover.Content class="dlabsos-popover-content" {side} {align} sideOffset={6}>
            <slot />
        </Popover.Content>
    </Popover.Portal>
</Popover.Root>

<style>
    @layer dlabsos.components {
        :global(.dlabsos-popover-trigger) {
            display: inline-flex;
            border: none;
            background: transparent;
            padding: 0;
            color: inherit;
            cursor: pointer;
        }

        /* Content renders via bits-ui Portal (moved to <body>), outside this component's template, so the selector must be :global. */
        :global(.dlabsos-popover-content) {
            background: var(--dlabsos-panel-bg);
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            box-shadow: var(--dlabsos-shadow-md);
            padding: var(--dlabsos-space-3);
            font-size: var(--dlabsos-fs-sm);
            color: var(--dlabsos-text);
            max-width: 20rem;
            z-index: 70;
        }
    }
</style>
