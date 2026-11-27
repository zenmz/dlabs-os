<!-- Left navigation column (macOS Settings / dwebenv WorkspaceSwitcher pattern); `actions` slot sits beside the traffic lights in a leading sidebar, `collapsed` hides it and hands the lights' room to the next column's header; styles in app.css (.dlabsos-sidebar*). -->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import { onDestroy, onMount } from 'svelte';
    import { createColumnResize } from '../../../lib/columnResize.js';
    import { findLeadingWindow, releaseWindowFlag } from '../../../lib/windowRoot.js';

    // A content heading belongs in <PageHeader>; there is no `title` prop.
    export let key = '';
    export let width = undefined;
    export let gap = undefined;
    export let surface = undefined; // undefined | 'soft'
    export let resizable = true;
    export let min = 160;
    export let max = 520;
    export let collapsed = false;

    // Inline display:none when collapsed: plugin styles that set the sidebar's display are unlayered and would beat a class.
    // null = use the `width` prop or default width from app.css (never dragged/saved).
    let savedWidth = null;
    let el;
    let rootWindow = null;

    const resize = createColumnResize(() => ({ key, min, max }), (w) => (savedWidth = w));

    $: widthCss = savedWidth !== null ? `${savedWidth}px` : typeof width === 'number' ? `${width}px` : width;
    $: gapCss = gap === 0 ? '0px' : typeof gap === 'number' ? `var(--dlabsos-space-${gap})` : gap;
    $: sidebarStyle = collapsed
        ? 'display:none'
        : [
              widthCss ? `width:${widthCss}` : '',
              gapCss ? `gap:${gapCss}` : '',
              surface === 'soft' ? 'background:var(--dlabsos-surface-soft)' : '',
          ].filter(Boolean).join('; ') || null;

    onMount(() => {
        if (el.parentElement?.classList.contains('dlabsos-split') && el.parentElement.firstElementChild === el) rootWindow = findLeadingWindow(el);
        rootWindow?.classList.add('has-root-sidebar');
        resize.load();
    });

    // Detected at mount only.
    onDestroy(() => releaseWindowFlag(rootWindow, 'has-root-sidebar', '.dlabsos-sidebar.is-window-root', el));
</script>

<aside bind:this={el} class="dlabsos-sidebar" class:is-window-root={rootWindow !== null} class:is-collapsed={collapsed} aria-hidden={collapsed || undefined} style={sidebarStyle}>
    {#if $$slots.actions}<div class="dlabsos-sidebar-actions"><slot name="actions" /></div>{/if}
    <div class="dlabsos-sidebar-scroll">
        {#if $$slots.header}<div class="dlabsos-sidebar-header"><slot name="header" /></div>{/if}
        <slot />
    </div>
</aside>
{#if resizable && !collapsed}
    <div
        class="dlabsos-sidebar-resizer"
        role="separator"
        aria-orientation="vertical"
        aria-label={$tr('ui.sidebar.resize')}
        on:pointerdown={resize.onDown}
        on:dblclick={resize.onReset}
    ></div>
{/if}
