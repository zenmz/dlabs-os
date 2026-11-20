<!-- Glass window frame with titlebar and body; geometry, drag and minimize stay with the caller. Footer and right inspector content come from ctx.window.* -->
<script>
    import { createEventDispatcher, onDestroy } from 'svelte';
    import { t } from '../../../lib/i18n/index.js';
    import ChevronLeft from '@lucide/svelte/icons/chevron-left';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import X from '@lucide/svelte/icons/x';
    import WindowFooterItems from './WindowFooterItems.svelte';

    export let title = '';
    export let focused = false;
    export let status = null;
    export let inspector = null;
    export let inspectorWidth = null;
    export let inspectorCollapsed = false;

    const dispatch = createEventDispatcher();

    // Mount the store-owned container via action: Svelte must not recreate its plugin-mounted content.
    function graft(node, el) {
        if (el) node.appendChild(el);
        return {
            update(next) {
                if (next && next !== node.firstChild) node.replaceChildren(next);
            },
            // Keep `el` on destroy: the store owns it so panels can be re-parented without losing plugin content.
            destroy() {},
        };
    }

    let resizing = false;
    // Held at component level so a drag can be cancelled on destroy; otherwise `gestureActive` sticks `true` and window-layout broadcasts are dropped.
    let stopResizing = null;

    function onResizeDown(event) {
        event.preventDefault();
        resizing = true;
        const handle = event.currentTarget;
        const pointerId = event.pointerId;
        // Capture guarantees pointerup/pointercancel reach the handle even when released outside the browser window.
        let captured = true;
        try {
            handle.setPointerCapture(pointerId);
        } catch {
            captured = false;
        }
        // The handle is only 5px wide; without capture, listen on `window` instead.
        const bus = captured ? handle : window;
        const startX = event.clientX;
        // Measured width, not `inspectorWidth`: it is null until first dragged.
        const startWidth = event.currentTarget.nextElementSibling?.getBoundingClientRect().width ?? 320;
        let lastWidth = startWidth;

        function onMove(e) {
            // Panel is on the right: dragging left widens it, so the delta is inverted.
            lastWidth = startWidth + (startX - e.clientX);
            dispatch('inspectorresize', { width: lastWidth, commit: false });
        }

        // Single exit path for every way a drag ends; `commit: true` must still fire on cancel to release `gestureActive`.
        const stop = () => {
            // Identity check: a newer drag must not have its listeners cleaned up by the old closure.
            if (stopResizing !== stop) return;
            stopResizing = null;
            resizing = false;
            try {
                handle.releasePointerCapture(pointerId);
            } catch {
                // Already released (e.g. pointercancel).
            }
            bus.removeEventListener('pointermove', onMove);
            bus.removeEventListener('pointerup', onEnd);
            bus.removeEventListener('pointercancel', onEnd);
            bus.removeEventListener('lostpointercapture', onEnd);
            // Commit once on end, not on every pointermove.
            dispatch('inspectorresize', { width: lastWidth, commit: true });
        };
        stopResizing = stop;

        // Use `lastWidth` from onMove, not the closing event coordinates, so the committed width matches what is rendered.
        function onEnd() {
            stop();
        }

        // With capture active, all pointer events are redirected to the handle.
        bus.addEventListener('pointermove', onMove);
        bus.addEventListener('pointerup', onEnd);
        // pointercancel: the OS took the pointer; pointerup will never arrive.
        bus.addEventListener('pointercancel', onEnd);
        // lostpointercapture: the handle was removed from the DOM mid-drag, so pointerup never arrives and `gestureActive` would stick.
        bus.addEventListener('lostpointercapture', onEnd);
    }

    /** Safety net: the handle lives in an `{#if}` and can be removed without the component being destroyed. */
    function resizeGuard() {
        return { destroy: () => stopResizing?.() };
    }

    onDestroy(() => stopResizing?.());
</script>

<div class="dlabsos-window" class:is-focused={focused}>
    <div
        class="dlabsos-window-titlebar"
        on:pointerdown={(e) => dispatch('titlepointerdown', e)}
        on:dblclick={(e) => { if (!e.target.closest('.dlabsos-window-dot')) dispatch('zoom'); }}
    >
        <div class="dlabsos-window-dots">
            <button class="dlabsos-window-dot dot-close" on:click={() => dispatch('close')} aria-label={$t('window.close')}>
                <svg class="dot-icon" viewBox="0 0 8 8" aria-hidden="true">
                    <path d="M1.5 1.5L6.5 6.5M6.5 1.5L1.5 6.5" stroke="rgb(77 13 4 / 0.7)" stroke-width="1.2" stroke-linecap="round" />
                </svg>
            </button>
            <button class="dlabsos-window-dot dot-min" on:click={() => dispatch('minimize')} aria-label={$t('window.minimize')}>
                <svg class="dot-icon" viewBox="0 0 8 8" aria-hidden="true">
                    <path d="M1.5 4H6.5" stroke="rgb(90 59 3 / 0.7)" stroke-width="1.2" stroke-linecap="round" />
                </svg>
            </button>
            <button class="dlabsos-window-dot dot-max" on:click={() => dispatch('fullscreen')} aria-label={$t('window.fullscreen')}>
                <svg class="dot-icon" viewBox="0 0 8 8" aria-hidden="true">
                    <path d="M4 1.5V6.5M1.5 4H6.5" stroke="rgb(6 66 6 / 0.7)" stroke-width="1.2" stroke-linecap="round" />
                </svg>
            </button>
        </div>
        <span class="dlabsos-window-title">{title}</span>
    </div>

    <div class="dlabsos-window-main">
        <slot />

        {#if inspector}
            {#if !inspectorCollapsed}
                <!-- Drag handle is a sibling <aside>, not a child, so it does not scroll with the panel content. -->
                <!-- svelte-ignore a11y-no-static-element-interactions -->
                <div
                    class="dlabsos-window-inspector-resizer"
                    class:is-active={resizing}
                    use:resizeGuard
                    on:pointerdown={onResizeDown}
                    on:dblclick={() => dispatch('inspectorresize', { width: null, commit: true })}
                ></div>
                <aside class="dlabsos-window-inspector" style:width={inspectorWidth ? `${inspectorWidth}px` : null}>
                    <header class="dlabsos-window-inspector-head">
                        <span class="dlabsos-window-inspector-title" title={inspector.title}>{inspector.title}</span>
                        <button
                            class="dlabsos-window-inspector-btn"
                            on:click={() => dispatch('inspectorcollapse', true)}
                            aria-label={$t('window.collapsePanel')}
                            title={$t('window.collapsePanel')}
                        ><ChevronRight size={13} strokeWidth={1.8} /></button>
                        <button
                            class="dlabsos-window-inspector-btn"
                            on:click={() => dispatch('inspectorclose')}
                            aria-label={$t('window.closePanel')}
                            title={$t('window.closePanel')}
                        ><X size={13} strokeWidth={1.8} /></button>
                    </header>
                    <div class="dlabsos-window-inspector-body" use:graft={inspector.el}></div>
                </aside>
            {:else}
                <!-- Collapsed: keep a thin edge strip so the panel can be reopened. -->
                <button
                    class="dlabsos-window-inspector-tab"
                    on:click={() => dispatch('inspectorcollapse', false)}
                    aria-label={$t('window.openPanel')}
                    title={inspector.title || $t('window.openPanel')}
                ><ChevronLeft size={13} strokeWidth={1.8} /></button>
            {/if}
        {/if}
    </div>

    {#if status}
        <footer
            class="dlabsos-window-footer"
            class:is-done={status.state === 'done'}
            class:is-failed={status.state === 'failed'}
        >
            <div class="dlabsos-window-footer-side"><WindowFooterItems items={status.left} /></div>
            <div class="dlabsos-window-footer-side"><WindowFooterItems items={status.right} /></div>
        </footer>
    {/if}
</div>

<style>
    .dlabsos-window {
        position: absolute;
        inset: 0;
        display: flex;
        flex-direction: column;
        border-radius: var(--dlabsos-radius-xl);
        overflow: hidden;
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-surface);
        backdrop-filter: blur(4px) saturate(180%);
        box-shadow: var(--dlabsos-window-shadow);
    }

    .dlabsos-window.is-focused {
        background: var(--dlabsos-surface-strong);
        backdrop-filter: none;
        box-shadow: var(--dlabsos-window-shadow-focused);
    }

    /* Card, code and controls follow the glass on unfocused windows; focused and fullscreen stay opaque. Floating elements use *-solid tokens. */
    :global(.desktop-window:not(.is-fullscreen)) .dlabsos-window:not(.is-focused) {
        --dlabsos-panel-bg: rgb(255 255 255 / 0.55);
        --dlabsos-panel-bg-muted: rgb(248 250 252 / 0.45);
        --dlabsos-input-bg: rgb(255 255 255 / 0.5);
    }

    :global(body[data-theme='dark'] .desktop-window:not(.is-fullscreen)) .dlabsos-window:not(.is-focused) {
        --dlabsos-panel-bg: rgb(20 26 34 / 0.55);
        --dlabsos-panel-bg-muted: rgb(26 33 43 / 0.45);
        --dlabsos-input-bg: rgb(10 15 21 / 0.5);
    }

    .dlabsos-window-titlebar {
        display: flex;
        align-items: center;
        gap: 0.6rem;
        padding: 0.6rem 0.85rem;
        /* Solid, not --dlabsos-divider: the focused window is opaque white in light mode, so a white line vanishes. */
        border-bottom: 1px solid var(--dlabsos-divider-solid);
        cursor: grab;
        user-select: none;
    }

    .dlabsos-window-titlebar:active {
        cursor: grabbing;
    }

    .dlabsos-window-dots {
        display: flex;
        gap: clamp(0.4rem, 0.55vw, 0.5rem);
    }

    .dlabsos-window-dot {
        display: flex;
        align-items: center;
        justify-content: center;
        width: clamp(0.8rem, 1vw, 0.95rem);
        height: clamp(0.8rem, 1vw, 0.95rem);
        border-radius: 9999px;
        border: none;
        padding: 0;
        cursor: pointer;
    }

    .dot-close { background: var(--dlabsos-window-close); }
    .dot-min { background: var(--dlabsos-window-min); }
    .dot-max { background: var(--dlabsos-window-max); }

    .dot-icon {
        width: 55%;
        height: 55%;
        opacity: 0;
        transition: opacity 0.1s ease;
        pointer-events: none;
    }

    .dlabsos-window-dots:hover .dot-icon {
        opacity: 1;
    }

    .dlabsos-window-title {
        font-size: 0.75rem;
        font-weight: 600;
        color: var(--dlabsos-text);
        margin: 0 auto;
        transform: translateX(-0.9rem);
    }

    /* `min-height: 0` is required or the footer is pushed out. */
    .dlabsos-window-main {
        display: flex;
        flex: 1;
        min-height: 0;
        min-width: 0;
    }

    /* ---- Inspector (panel kanan) ---- */

    .dlabsos-window-inspector {
        /* Default width; overridden inline once dragged or restored from window_layout. */
        width: 20rem;
        flex: none;
        display: flex;
        flex-direction: column;
        min-height: 0;
        /* Solid, not --dlabsos-divider, for the same reason as the titlebar; this edge is the drag affordance. */
        border-left: 1px solid var(--dlabsos-divider-solid);
    }

    .dlabsos-window-inspector-head {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-1);
        padding: 0.45rem 0.5rem 0.45rem 0.75rem;
        border-bottom: 1px solid var(--dlabsos-divider-solid);
        flex: none;
    }

    .dlabsos-window-inspector-title {
        flex: 1;
        min-width: 0;
        font-size: var(--dlabsos-fs-sm);
        font-weight: var(--dlabsos-fw-semibold);
        color: var(--dlabsos-text);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .dlabsos-window-inspector-btn {
        display: flex;
        align-items: center;
        justify-content: center;
        width: 1.35rem;
        height: 1.35rem;
        flex: none;
        padding: 0;
        border: none;
        border-radius: var(--dlabsos-radius-sm);
        background: transparent;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
    }

    .dlabsos-window-inspector-btn:hover {
        background: var(--dlabsos-surface-hover);
        color: var(--dlabsos-text);
    }

    /* Scroll owner: the window body is `overflow: clip`, so scrolling must live here. */
    .dlabsos-window-inspector-body {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
    }

    .dlabsos-window-inspector-resizer {
        width: 5px;
        flex: none;
        margin-right: -2px;
        cursor: col-resize;
        z-index: 1;
        background: transparent;
        transition: background 0.12s ease;
    }

    .dlabsos-window-inspector-resizer:hover,
    .dlabsos-window-inspector-resizer.is-active {
        background: rgb(var(--dlabsos-blue-rgb) / 0.6);
    }

    .dlabsos-window-inspector-tab {
        flex: none;
        width: 1.1rem;
        display: flex;
        align-items: center;
        justify-content: center;
        padding: 0;
        border: none;
        border-left: 1px solid var(--dlabsos-divider-solid);
        background: transparent;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
    }

    .dlabsos-window-inspector-tab:hover {
        background: var(--dlabsos-surface-hover);
        color: var(--dlabsos-text);
    }

    /* ---- Footer (status bar): flex-child so the body shrinks; transparent to follow the glass layer and skin. ---- */
    .dlabsos-window-footer {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--dlabsos-space-2);
        flex: none;
        padding: 0.4rem 0.75rem;
        border-top: 1px solid var(--dlabsos-divider-solid);
        font-size: 0.72rem;
        color: var(--dlabsos-text);
    }

    .dlabsos-window-footer-side {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-2);
        min-width: 0;
    }

    /* Item styles live in WindowFooterItems.svelte; `state` colors the whole row and cascades to items. */
    .dlabsos-window-footer.is-done { color: var(--dlabsos-green); }
    .dlabsos-window-footer.is-failed { color: var(--dlabsos-danger); }
</style>
