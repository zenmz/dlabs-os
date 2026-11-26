<!-- Left navigation column (macOS Settings / dwebenv WorkspaceSwitcher pattern); styles in app.css (.dlabsos-sidebar*). -->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import { onDestroy, onMount } from 'svelte';
    import { getSidebarWidth, loadSidebarWidths, resetSidebarWidth, saveSidebarWidth } from '../../../lib/sidebarWidth.js';
    import { findLeadingWindow, releaseWindowFlag } from '../../../lib/windowRoot.js';

    // A content heading belongs in <PageHeader>; there is no `title` prop.
    export let key = '';
    export let resizable = true;
    export let min = 160;
    export let max = 520;

    // null = use the default width from app.css (never dragged/saved).
    let width = null;
    let el;
    let rootWindow = null;

    onMount(() => {
        if (el.parentElement?.classList.contains('dlabsos-split') && el.parentElement.firstElementChild === el) rootWindow = findLeadingWindow(el);
        rootWindow?.classList.add('has-root-sidebar');
    });

    // Detected at mount only.
    onDestroy(() => releaseWindowFlag(rootWindow, 'has-root-sidebar', '.dlabsos-sidebar.is-window-root', el));

    onMount(async () => {
        if (!key) return;
        await loadSidebarWidths();
        width = getSidebarWidth(key);
    });

    function onDown(event) {
        event.preventDefault();
        const startX = event.clientX;
        // Measured width, not `width`: it is null before any drag, and the drag must start from the displayed default.
        const startWidth = event.currentTarget.previousElementSibling?.getBoundingClientRect().width ?? min;

        function onMove(e) {
            width = Math.min(max, Math.max(min, Math.round(startWidth + (e.clientX - startX))));
        }

        function onUp() {
            window.removeEventListener('pointermove', onMove);
            // Persist at the commit point only, not on every pointermove.
            if (key && width !== null) saveSidebarWidth(key, width);
        }

        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onUp, { once: true });
    }

    function onReset() {
        width = null;
        if (key) resetSidebarWidth(key);
    }
</script>

<aside bind:this={el} class="dlabsos-sidebar" class:is-window-root={rootWindow !== null} style={width === null ? null : `width:${width}px`}>
    <div class="dlabsos-sidebar-scroll"><slot /></div>
</aside>
{#if resizable}
    <div
        class="dlabsos-sidebar-resizer"
        role="separator"
        aria-orientation="vertical"
        aria-label={$tr('ui.sidebar.resize')}
        on:pointerdown={onDown}
        on:dblclick={onReset}
    ></div>
{/if}
