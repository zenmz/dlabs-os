<!-- Joined button group (zoom tool, mode picker, toolbar cluster): merges borders and flattens inner radii. -->
<script>
    let klass = '';
    export { klass as class };
    export let size = null; // null | 'sm'
</script>

<div class="dlabsos-button-group {klass}" class:sm={size === 'sm'} role="group" {...$$restProps}>
    <slot />
</div>

<style>
    @layer dlabsos.components {
        .dlabsos-button-group {
            display: inline-flex;
            align-items: center;
            vertical-align: middle;
        }

        /* Join borders and set child Button radii */
        .dlabsos-button-group :global(.dlabsos-btn) {
            position: relative;
            border-radius: 0;
            margin-left: -1px;
        }

        .dlabsos-button-group :global(.dlabsos-btn:first-child) {
            margin-left: 0;
            border-top-left-radius: var(--dlabsos-radius-md);
            border-bottom-left-radius: var(--dlabsos-radius-md);
        }

        .dlabsos-button-group :global(.dlabsos-btn:last-child) {
            border-top-right-radius: var(--dlabsos-radius-md);
            border-bottom-right-radius: var(--dlabsos-radius-md);
        }

        .dlabsos-button-group :global(.dlabsos-btn:only-child) {
            border-radius: var(--dlabsos-radius-md);
        }

        /* Raise z-index on hover/focus so the border is not covered by siblings */
        .dlabsos-button-group :global(.dlabsos-btn:hover),
        .dlabsos-button-group :global(.dlabsos-btn:focus) {
            z-index: 1;
        }

        .dlabsos-button-group :global(.dlabsos-btn:active) {
            z-index: 2;
        }
    }
</style>
