<!-- PageHeader: sticky glass band at the top of <Content> with a back/forward pill and the page title (macOS Settings pattern); drive `canBack`/`canForward` from createNavHistory, `align="center"` for title-only store headers; dispatches `back`/`forward`, `actions` slot on the right. Part of @dlabsos/ui. -->
<script>
    import { createEventDispatcher } from 'svelte';
    import ChevronLeft from '@lucide/svelte/icons/chevron-left';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import { t } from '../../../lib/i18n/index.js';
    import Button from '../primitives/Button.svelte';
    import ButtonGroup from '../primitives/ButtonGroup.svelte';

    export let title = '';
    export let canBack = false;
    export let canForward = false;
    export let nav = true;
    export let level = 2;
    export let align = 'start';

    const dispatch = createEventDispatcher();
</script>

<header class="dlabsos-page-header" class:is-center={align === 'center'}>
    {#if nav}
        <ButtonGroup variant="capsule" separated class="dlabsos-page-header-nav" aria-label={$t('ui.pageHeader.navigation')}>
            <Button variant="ghost" iconOnly disabled={!canBack} aria-label={$t('ui.pageHeader.back')} on:click={() => dispatch('back')}>
                <ChevronLeft size={16} strokeWidth={2} />
            </Button>
            <Button variant="ghost" iconOnly disabled={!canForward} aria-label={$t('ui.pageHeader.forward')} on:click={() => dispatch('forward')}>
                <ChevronRight size={16} strokeWidth={2} />
            </Button>
        </ButtonGroup>
    {/if}
    <svelte:element this={`h${level}`} class="dlabsos-page-header-title">{#if title}{title}{:else}<slot />{/if}</svelte:element>
    {#if $$slots.actions}<div class="dlabsos-page-header-actions"><slot name="actions" /></div>{/if}
</header>

<style>
    @layer dlabsos.components {
    /* Same height as the window top zone so the pill and title line up with the traffic lights; content scrolls under the band. */
    .dlabsos-page-header {
        position: sticky;
        top: 0;
        /* Above in-flow content that raises itself to z-index 2 (pressed ButtonGroup, dragged tab); below popovers. */
        z-index: 3;
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-4);
        min-height: var(--dlabsos-window-bar-h);
        padding: 0 var(--dlabsos-space-4) 0 var(--dlabsos-band-inset-start, var(--dlabsos-space-4));
        flex-shrink: 0;
        background: var(--dlabsos-material-bar-bg);
        -webkit-backdrop-filter: var(--dlabsos-material-bar-filter);
        backdrop-filter: var(--dlabsos-material-bar-filter);
        transition: box-shadow 0.15s ease;
    }

    :global(.dlabsos-content.is-scrolled) > .dlabsos-page-header:first-child {
        box-shadow: 0 1px 0 var(--dlabsos-group-separator);
    }

    @media (prefers-reduced-transparency: reduce) {
        .dlabsos-page-header {
            background: var(--dlabsos-surface-strong);
            -webkit-backdrop-filter: none;
            backdrop-filter: none;
        }
    }

    /* Three columns keep the title centred on the window regardless of what sits left or right. */
    .dlabsos-page-header.is-center {
        display: grid;
        grid-template-columns: 1fr minmax(0, auto) 1fr;
    }

    .is-center > :global(.dlabsos-page-header-nav) {
        grid-column: 1;
        justify-self: start;
    }

    .is-center > .dlabsos-page-header-title {
        grid-column: 2;
        text-align: center;
    }

    .is-center > .dlabsos-page-header-actions {
        grid-column: 3;
        justify-self: end;
    }

    /* At the top of a padded <Content> it cancels the padding to sit flush with the window edge. */
    :global(.dlabsos-content:not(.is-flush)) > .dlabsos-page-header:first-child {
        margin: calc(-1 * var(--dlabsos-content-pad)) calc(-1 * var(--dlabsos-content-pad)) var(--dlabsos-space-1);
        /* The sticky edge sits inside the scroller's padding, so the band would otherwise stop one padding below the window top. */
        top: calc(-1 * var(--dlabsos-content-pad));
    }

    .dlabsos-page-header-title {
        flex: 1;
        min-width: 0;
        margin: 0;
        font-size: var(--dlabsos-fs-lg);
        font-weight: var(--dlabsos-fw-bold);
        color: var(--dlabsos-text);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .dlabsos-page-header-actions {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-2);
    }
    }
</style>
