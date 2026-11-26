<!-- PageHeader: content-area header with a back/forward pill and the page title (macOS Settings pattern); dispatches `back`/`forward`, `actions` slot on the right. Part of @dlabsos/ui. -->
<script>
    import { createEventDispatcher } from 'svelte';
    import ChevronLeft from '@lucide/svelte/icons/chevron-left';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import { t } from '../../../lib/i18n/index.js';

    export let title = '';
    export let canBack = false;
    export let canForward = false;
    export let nav = true;
    export let level = 2;

    const dispatch = createEventDispatcher();
</script>

<header class="dlabsos-page-header">
    {#if nav}
        <div class="dlabsos-page-header-nav" role="group" aria-label={$t('ui.pageHeader.navigation')}>
            <button type="button" disabled={!canBack} aria-label={$t('ui.pageHeader.back')} on:click={() => dispatch('back')}>
                <ChevronLeft size={16} strokeWidth={2} />
            </button>
            <span class="dlabsos-page-header-sep" aria-hidden="true"></span>
            <button type="button" disabled={!canForward} aria-label={$t('ui.pageHeader.forward')} on:click={() => dispatch('forward')}>
                <ChevronRight size={16} strokeWidth={2} />
            </button>
        </div>
    {/if}
    <svelte:element this={`h${level}`} class="dlabsos-page-header-title">{#if title}{title}{:else}<slot />{/if}</svelte:element>
    {#if $$slots.actions}<div class="dlabsos-page-header-actions"><slot name="actions" /></div>{/if}
</header>

<style>
    @layer dlabsos.components {
    /* Same height as the window top zone so the pill and title line up with the traffic lights. */
    .dlabsos-page-header {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-4);
        min-height: var(--dlabsos-window-bar-h);
        padding: 0 var(--dlabsos-space-4);
        flex-shrink: 0;
    }

    /* At the top of a padded <Content> it cancels the padding to sit flush with the window edge. */
    :global(.dlabsos-content:not(.is-flush)) > .dlabsos-page-header:first-child {
        margin: calc(-1 * var(--dlabsos-content-pad)) calc(-1 * var(--dlabsos-content-pad)) var(--dlabsos-space-1);
    }

    .dlabsos-page-header-nav {
        display: inline-flex;
        align-items: center;
        height: 1.9rem;
        padding: 0 0.15rem;
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-panel-bg);
        box-shadow: 0 0 0 1px var(--dlabsos-group-separator), var(--dlabsos-shadow-sm);
    }

    .dlabsos-page-header-nav button {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 1.9rem;
        height: 1.6rem;
        padding: 0;
        border: none;
        border-radius: var(--dlabsos-radius-full);
        background: transparent;
        color: var(--dlabsos-text);
        cursor: pointer;
    }

    .dlabsos-page-header-nav button:not(:disabled):hover {
        background: var(--dlabsos-fill-secondary);
    }

    .dlabsos-page-header-nav button:disabled {
        color: var(--dlabsos-text-dim);
        opacity: 0.6;
        cursor: default;
    }

    .dlabsos-page-header-sep {
        width: 1px;
        height: 1rem;
        background: var(--dlabsos-group-separator);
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
