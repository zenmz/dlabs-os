<!-- Joined button group (zoom tool, mode picker, toolbar cluster): merges borders and flattens inner radii; `variant="capsule"` = macOS toolbar pill of borderless icon buttons (PageHeader back/forward, detail-pane tool clusters), `separated` draws hairlines between them. -->
<script>
    let klass = '';
    export { klass as class };
    export let size = null; // null | 'sm'
    export let variant = 'joined'; // 'joined' | 'capsule'
    export let separated = false;
</script>

<div class="dlabsos-button-group {klass}" class:sm={size === 'sm'} class:is-capsule={variant === 'capsule'} class:is-separated={separated} role="group" {...$$restProps}>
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

        .dlabsos-button-group.is-capsule {
            height: 1.9rem;
            padding: 0 0.15rem;
            border-radius: var(--dlabsos-radius-full);
            background: var(--dlabsos-panel-bg);
            box-shadow: 0 0 0 1px var(--dlabsos-group-separator), var(--dlabsos-shadow-sm);
        }

        .dlabsos-button-group.is-capsule :global(.dlabsos-btn) {
            width: 1.9rem;
            min-width: 1.9rem;
            height: 1.6rem;
            margin: 0;
            padding: 0;
            border: none;
            border-radius: var(--dlabsos-radius-full);
            background: transparent;
            color: var(--dlabsos-text);
            box-shadow: none;
        }

        .dlabsos-button-group.is-capsule :global(.dlabsos-btn:not(:disabled):hover) {
            background: var(--dlabsos-fill-secondary);
        }

        .dlabsos-button-group.is-capsule :global(.dlabsos-btn:disabled) {
            color: var(--dlabsos-text-dim);
            opacity: 0.6;
        }

        .dlabsos-button-group.is-separated :global(.dlabsos-btn + .dlabsos-btn)::before {
            content: '';
            position: absolute;
            left: 0;
            top: 50%;
            width: 1px;
            height: 1rem;
            transform: translateY(-50%);
            background: var(--dlabsos-group-separator);
            pointer-events: none;
        }
    }
</style>
