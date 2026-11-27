<!-- DialogContent: flex-1 vertically scrollable dialog body with focus-ring-safe padding compensation. Part of @dlabsos/ui. -->
<script>
    export let flush = false;
    export let gap = 3; // token index 1..6 or CSS length

    let klass = '';
    export { klass as class };

    $: resolvedGap = typeof gap === 'number' ? `var(--dlabsos-space-${gap})` : gap;
</script>

<div
    class="dlabsos-modal-body {klass}"
    class:is-flush={flush}
    style:gap={resolvedGap}
    {...$$restProps}
>
    <slot />
</div>

<style>
    @layer dlabsos.components {
        .dlabsos-modal-body {
            flex: 1 1 auto;
            min-height: 0;
            min-width: 0;
            overflow-y: auto;
            overflow-x: hidden;
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-3);
            /* Negative margin + matching padding keeps 3px focus rings unclipped while aligning content flush with header/footer. */
            margin: calc(-1 * var(--dlabsos-space-1)) calc(-1 * var(--dlabsos-space-2));
            padding: var(--dlabsos-space-1) var(--dlabsos-space-2);
        }

        .dlabsos-modal-body.is-flush {
            margin: 0;
            padding: 0;
        }
    }
</style>
