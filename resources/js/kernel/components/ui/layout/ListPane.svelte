<!-- ListPane: middle column of a three-pane window (Notes/Mail pattern) between <Sidebar> and the detail <Content>; bar-height header with `title`/`subtitle` that drags the window, slots `leading` (sidebar toggle while folded) and `actions`, its own scroller for <ListSection>s; `key` persists the dragged width like <Sidebar>. Part of @dlabsos/ui. -->
<script>
    import { onMount } from 'svelte';
    import { t as tr } from '../../../lib/i18n/index.js';
    import { createColumnResize } from '../../../lib/columnResize.js';

    export let key = '';
    export let width = undefined;
    export let title = '';
    export let subtitle = '';
    export let resizable = true;
    export let min = 200;
    export let max = 520;

    let savedWidth = null;
    const resize = createColumnResize(() => ({ key, min, max }), (w) => (savedWidth = w));

    $: widthCss = savedWidth !== null ? `${savedWidth}px` : typeof width === 'number' ? `${width}px` : width;

    onMount(() => resize.load());
</script>

<section class="dlabsos-list-pane" style={widthCss ? `width:${widthCss}` : null}>
    <header class="dlabsos-list-pane-header">
        {#if $$slots.leading}<div class="dlabsos-list-pane-leading"><slot name="leading" /></div>{/if}
        <div class="dlabsos-list-pane-heading">
            {#if title}<h2 class="dlabsos-list-pane-title">{title}</h2>{/if}
            {#if subtitle}<span class="dlabsos-list-pane-subtitle">{subtitle}</span>{/if}
        </div>
        {#if $$slots.actions}<div class="dlabsos-list-pane-actions"><slot name="actions" /></div>{/if}
    </header>
    <div class="dlabsos-list-pane-body"><slot /></div>
</section>
{#if resizable}
    <div
        class="dlabsos-sidebar-resizer"
        role="separator"
        aria-orientation="vertical"
        aria-label={$tr('ui.sidebar.resize')}
        on:pointerdown={resize.onDown}
        on:dblclick={resize.onReset}
    ></div>
{/if}

<style>
    @layer dlabsos.components {
    .dlabsos-list-pane {
        display: flex;
        flex-direction: column;
        width: 20rem;
        flex-shrink: 0;
        min-height: 0;
        border-right: 1px solid var(--dlabsos-group-separator);
    }

    .dlabsos-list-pane-header {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-3);
        min-height: var(--dlabsos-window-bar-h);
        padding: var(--dlabsos-space-1) var(--dlabsos-space-3) var(--dlabsos-space-1) var(--dlabsos-band-inset-start, var(--dlabsos-space-4));
        flex-shrink: 0;
    }

    .dlabsos-list-pane-leading,
    .dlabsos-list-pane-actions {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-1);
        flex-shrink: 0;
    }

    .dlabsos-list-pane-heading {
        display: flex;
        flex-direction: column;
        flex: 1;
        min-width: 0;
        line-height: 1.25;
    }

    .dlabsos-list-pane-title {
        margin: 0;
        font-size: var(--dlabsos-fs-body);
        font-weight: var(--dlabsos-fw-bold);
        color: var(--dlabsos-text);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .dlabsos-list-pane-subtitle {
        font-size: var(--dlabsos-fs-xs);
        color: var(--dlabsos-text-muted);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    /* No top padding: ListSection headings stick to the scroller's padding edge. */
    .dlabsos-list-pane-body {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        overscroll-behavior: contain;
        padding: 0 var(--dlabsos-space-2) var(--dlabsos-space-3);
    }
    }
</style>
