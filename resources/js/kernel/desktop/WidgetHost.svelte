<script>
    // Renders rail/overlay widget surfaces on a 24x14 virtual grid spanning the desktop; `window` surfaces are mounted by Window.svelte.
    // Every grid surface gets resize handles; `.grid-slot` stretches to the reserved colSpan/rowSpan so render size matches the size used for collision detection.
    import { onDestroy, onMount, tick, mount as mountComponent, unmount as unmountComponent } from 'svelte';
    import XIcon from '@lucide/svelte/icons/x';
    import { loadWidget, widgetSurfaces } from './widgetLoader.js';
    import { buildCtx } from '../sdk/buildCtx.js';
    import { locale, ensureCatalog, t, tSync } from '@dlabsos/i18n';
    import { get } from 'svelte/store';
    import { license } from '../license/client.js';
    import { CORE_PRODUCT_ID, surfacesBlockedByCoreGate } from '../license/restrictedShell.js';
    import LicenseGate from './LicenseGate.svelte';
    import {
        GRID_COLS,
        GRID_ROWS,
        RAIL_ROW_GAP,
        widgetLayout,
        loadWidgetLayout,
        saveWidgetLayout,
        setWidgetHidden,
        isWidgetHidden,
        layoutFor,
        minSpanFor,
        hasSavedPosition,
        clampToGrid,
        rectsOverlap,
        findFreeSlot,
        clampResizeBox,
    } from './widgetLayoutStore.js';

    // The Rust host loads widget manifests at runtime, so the surface list is a store and must stay reactive.
    $: surfaces = $widgetSurfaces;
    const byOrder = (a, b) => (a.order ?? 0) - (b.order ?? 0);
    $: railSurfaces = surfaces.filter((s) => s.kind === 'rail').sort(byOrder);
    $: overlaySurfaces = surfaces.filter((s) => s.kind === 'overlay').sort(byOrder);
    $: gridSurfaces = [...railSurfaces, ...overlaySurfaces];

    const keyOf = (s) => `${s.slug}:${s.id}`;

    onMount(loadWidgetLayout);

    // Core-gated surfaces are hidden instead of gated one by one (a desktop full of warning boards is hostile while recovering a license); Window.svelte still gates because the user opens it.
    let coreBlocked = new Set();
    let gateSeq = 0;
    async function refreshCoreBlocked(targetSurfaces) {
        const seq = ++gateSeq;
        const blocked = await surfacesBlockedByCoreGate(
            targetSurfaces.map((s) => s.slug),
            async () => (await license.require(CORE_PRODUCT_ID)).allowed,
        );
        if (seq === gateSeq) coreBlocked = blocked;
    }
    $: refreshCoreBlocked(gridSurfaces);

    let gridEl;

    // Real cell size accounts for `gap` so pixel<->cell conversion stays accurate.
    function cellSize(rect) {
        const cs = getComputedStyle(gridEl);
        const colGap = parseFloat(cs.columnGap) || 0;
        const rowGap = parseFloat(cs.rowGap) || 0;
        return {
            cellW: (rect.width - colGap * (GRID_COLS - 1)) / GRID_COLS,
            cellH: (rect.height - rowGap * (GRID_ROWS - 1)) / GRID_ROWS,
        };
    }

    let dragKey = null;
    let dragSpan = { colSpan: 1, rowSpan: 1 };
    let dragOffset = { x: 0, y: 0 };
    let dragPos = null;

    let resizeKey = null;
    let resizeDir = null;
    let resizeMinSpan = { minColSpan: 1, minRowSpan: 1 };
    let resizeStart = { col: 0, row: 0, colSpan: 1, rowSpan: 1 };
    let resizeStartPx = { x: 0, y: 0 };
    let resizeBox = null;

    // Drag/resize preview is kept apart from $widgetLayout to avoid a store write per frame; saved once on pointerup.
    $: visibleSurfaces = gridSurfaces.filter((s) => !coreBlocked.has(s.slug) && !isWidgetHidden(keyOf(s), $widgetLayout));

    $: positioned = (() => {
        let cumulativeRailRow = 0;
        return visibleSurfaces.map((s) => {
            const key = keyOf(s);
            let layout = layoutFor(key, s, $widgetLayout);

            if (s.kind === 'rail') {
                if (!hasSavedPosition(key, $widgetLayout)) {
                    layout = { ...layout, row: cumulativeRailRow };
                }
                cumulativeRailRow += layout.rowSpan + RAIL_ROW_GAP;
            }

            if (dragKey === key && dragPos) layout = { ...layout, col: dragPos.col, row: dragPos.row };
            if (resizeKey === key && resizeBox) layout = { ...resizeBox };
            return { ...s, ...layout, key };
        });
    })();

    function otherRects(excludeKey) {
        return positioned
            .filter((p) => p.key !== excludeKey)
            .map((p) => ({ col: p.col, row: p.row, colSpan: p.colSpan, rowSpan: p.rowSpan }));
    }

    // A re-shown widget keeps its old slot, which another widget may have taken meanwhile: move it to the nearest free slot.
    let prevHidden = null;
    $: hiddenNow = new Set(gridSurfaces.map(keyOf).filter((k) => isWidgetHidden(k, $widgetLayout)));
    $: {
        if (prevHidden) {
            for (const k of prevHidden) {
                if (!hiddenNow.has(k)) tick().then(() => relocateIfOverlapping(k));
            }
        }
        prevHidden = hiddenNow;
    }

    function relocateIfOverlapping(key) {
        const me = positioned.find((p) => p.key === key);
        if (!me) return;
        const others = otherRects(key);
        if (!others.some((o) => rectsOverlap(me, o))) return;
        const slot = findFreeSlot({ col: me.col, row: me.row }, { colSpan: me.colSpan, rowSpan: me.rowSpan }, others);
        saveWidgetLayout(key, { col: slot.col, row: slot.row });
    }

    function startDrag(event, s) {
        event.preventDefault();
        if (!gridEl) return;

        const key = keyOf(s);
        // Rails never dragged sit at a stacked row that only `positioned` knows, not layoutFor.
        const layout = positioned.find((p) => p.key === key) ?? layoutFor(key, s, $widgetLayout);
        const rect = gridEl.getBoundingClientRect();
        const { cellW, cellH } = cellSize(rect);

        dragKey = key;
        dragSpan = { colSpan: layout.colSpan, rowSpan: layout.rowSpan };
        dragPos = { col: layout.col, row: layout.row };
        dragOffset = {
            x: event.clientX - (rect.left + layout.col * cellW),
            y: event.clientY - (rect.top + layout.row * cellH),
        };

        window.addEventListener('pointermove', onDrag);
        window.addEventListener('pointerup', stopDrag, { once: true });
    }

    function onDrag(event) {
        if (!dragKey || !gridEl) return;
        const rect = gridEl.getBoundingClientRect();
        const { cellW, cellH } = cellSize(rect);
        const col = Math.round((event.clientX - dragOffset.x - rect.left) / cellW);
        const row = Math.round((event.clientY - dragOffset.y - rect.top) / cellH);
        const target = clampToGrid(col, row, dragSpan.colSpan, dragSpan.rowSpan);
        // Resolve collisions live so the preview matches the final saved position.
        dragPos = findFreeSlot(target, dragSpan, otherRects(dragKey));
    }

    function stopDrag() {
        if (dragKey && dragPos) {
            saveWidgetLayout(dragKey, { col: dragPos.col, row: dragPos.row });
        }
        dragKey = null;
        dragPos = null;
        window.removeEventListener('pointermove', onDrag);
        // Also removed explicitly so cleanup is safe when called from onDestroy before the event fires.
        window.removeEventListener('pointerup', stopDrag);
    }

    function startResize(event, dir, s) {
        event.preventDefault();
        event.stopPropagation();
        if (!gridEl) return;

        const key = keyOf(s);
        // Rails never dragged sit at a stacked row that only `positioned` knows, not layoutFor.
        const layout = positioned.find((p) => p.key === key) ?? layoutFor(key, s, $widgetLayout);

        resizeKey = key;
        resizeDir = dir;
        resizeMinSpan = minSpanFor(s);
        resizeStart = { col: layout.col, row: layout.row, colSpan: layout.colSpan, rowSpan: layout.rowSpan };
        resizeStartPx = { x: event.clientX, y: event.clientY };
        resizeBox = { ...resizeStart };

        window.addEventListener('pointermove', onResize);
        window.addEventListener('pointerup', stopResize, { once: true });
    }

    function onResize(event) {
        if (!resizeKey || !gridEl) return;
        const rect = gridEl.getBoundingClientRect();
        const { cellW, cellH } = cellSize(rect);
        const dCol = Math.round((event.clientX - resizeStartPx.x) / cellW);
        const dRow = Math.round((event.clientY - resizeStartPx.y) / cellH);
        const s = resizeStart;
        const west = resizeDir.includes('w');
        const north = resizeDir.includes('n');

        let colSpan = s.colSpan;
        let rowSpan = s.rowSpan;
        if (west) colSpan -= dCol;
        else if (resizeDir.includes('e')) colSpan += dCol;
        if (north) rowSpan -= dRow;
        else if (resizeDir.includes('s')) rowSpan += dRow;

        // The edge opposite the handle is the anchor, so only the dragged edge may reach the grid border.
        const maxColSpan = west ? s.col + s.colSpan : GRID_COLS - s.col;
        const maxRowSpan = north ? s.row + s.rowSpan : GRID_ROWS - s.row;
        colSpan = Math.min(Math.max(colSpan, resizeMinSpan.minColSpan), maxColSpan);
        rowSpan = Math.min(Math.max(rowSpan, resizeMinSpan.minRowSpan), maxRowSpan);

        resizeBox = clampResizeBox(s, { colSpan, rowSpan }, { west, north }, otherRects(resizeKey));
    }

    function stopResize() {
        if (resizeKey && resizeBox) {
            saveWidgetLayout(resizeKey, resizeBox);
        }
        resizeKey = null;
        resizeBox = null;
        window.removeEventListener('pointermove', onResize);
        window.removeEventListener('pointerup', stopResize);
    }

    onDestroy(() => {
        stopDrag();
        stopResize();
    });

    // Mounts the widget surface onto the node and unmounts it on release; the ES module cache shares one bundle instance per slug.
    // Manifests with `license.required` and no active entitlement mount LicenseGate; manifests without `license` fail open. The core gate is handled earlier (see `coreBlocked`).
    function surface(node, s) {
        let bundle;
        let gateInstance;
        const ctx = buildCtx({ slug: s.slug, kind: s.kind, dialogKey: `widget:${keyOf(s)}`, surfaceId: s.id, apiBase: s.apiBase, manifest: s });

        (async () => {
            // The core gate is handled upstream (`coreBlocked`); only per-package gates remain here.
            if (s.license?.required && s.license?.product_id) {
                const decision = await license.require(s.license.product_id);
                if (!decision.allowed) {
                    gateInstance = mountComponent(LicenseGate, {
                        target: node,
                        props: {
                            productId: s.license.product_id,
                            decision,
                            openMarket: ctx.license.openMarket,
                        },
                    });
                    return;
                }
            }
            try {
                bundle = await loadWidget(s.slug);
                // Lazy package catalog must be ready before mount so the first frame shows no raw keys.
                await ensureCatalog(s.slug, get(locale));
                bundle.mountSurface(s.id, node, ctx);
            } catch (err) {
                node.textContent = tSync('desktop.widgetLoadFailed', { message: err.message });
            }
        })();

        return {
            destroy() {
                bundle?.unmountSurface?.(s.id);
                if (gateInstance) unmountComponent(gateInstance);
            },
        };
    }
</script>

{#if positioned.length > 0}
    <div class="desktop-widget-grid" bind:this={gridEl}>
        {#each positioned as s (s.key)}
            <div
                class="grid-slot"
                class:is-dragging={dragKey === s.key}
                class:is-resizing={resizeKey === s.key}
                style="grid-column:{s.col + 1} / span {s.colSpan}; grid-row:{s.row + 1} / span {s.rowSpan};"
            >
                <!-- Dedicated strip in the card's top padding: holds the pointer itself, so text and clickable cards below stay untouched. -->
                <div class="grid-slot-drag" role="presentation" title={$t('widgetHost.drag')} on:pointerdown={(e) => startDrag(e, s)}>
                    <span class="grid-slot-grabber" aria-hidden="true"></span>
                </div>
                <button
                    type="button"
                    class="grid-slot-close"
                    aria-label={$t('widgetHost.hide', { name: s.widgetName })}
                    title={$t('widgetHost.hideHint')}
                    on:click={() => setWidgetHidden(s.key, true)}
                >
                    <XIcon size={12} strokeWidth={2.75} aria-hidden="true" />
                </button>
                <div class="desktop-widget-slot" use:surface={s}></div>

                <div class="resize-edge resize-edge-n" on:pointerdown={(e) => startResize(e, 'n', s)}></div>
                <div class="resize-edge resize-edge-s" on:pointerdown={(e) => startResize(e, 's', s)}></div>
                <div class="resize-edge resize-edge-e" on:pointerdown={(e) => startResize(e, 'e', s)}></div>
                <div class="resize-edge resize-edge-w" on:pointerdown={(e) => startResize(e, 'w', s)}></div>
                <div class="resize-corner resize-corner-nw" on:pointerdown={(e) => startResize(e, 'nw', s)}></div>
                <div class="resize-corner resize-corner-ne" on:pointerdown={(e) => startResize(e, 'ne', s)}></div>
                <div class="resize-corner resize-corner-sw" on:pointerdown={(e) => startResize(e, 'sw', s)}></div>
                <div class="resize-corner resize-corner-se" on:pointerdown={(e) => startResize(e, 'se', s)}>
                    <span class="resize-grip" aria-hidden="true"></span>
                </div>
            </div>
        {/each}
    </div>
{/if}

<style>
    .desktop-widget-grid {
        position: fixed;
        /* Inset from the screen edge; getBoundingClientRect() in the script already accounts for it. */
        inset: 1rem;
        /* Below desktop-windows-layer (z-index 5) so windows cover the widget grid. */
        z-index: 1;
        display: grid;
        grid-template-columns: repeat(24, 1fr);
        grid-template-rows: repeat(14, 1fr);
        /* Gap between cells; cellSize() accounts for it in pixel<->cell conversion. */
        gap: 0.75rem;
        /* Empty grid area must not block desktop clicks; filled .grid-slot re-enables them. */
        pointer-events: none;
    }

    .grid-slot {
        position: relative;
        pointer-events: auto;
        /* STRETCH (default grid item): render size must not exceed the reserved colSpan/rowSpan, so overlay widgets must be fluid (100%/100%). */
        min-width: 0;
        min-height: 0;
    }

    .grid-slot.is-dragging,
    .grid-slot.is-resizing {
        z-index: 1;
        opacity: 0.85;
    }

    .desktop-widget-slot {
        display: contents;
    }

    .grid-slot.is-dragging {
        user-select: none;
    }

    /* Below resize-edge-n (top 0.25rem); thin enough to stay in every card's top padding. */
    .grid-slot-drag {
        position: absolute;
        top: 0.25rem;
        left: 1.4rem;
        right: 1.4rem;
        height: 0.6rem;
        z-index: 2;
        display: flex;
        align-items: center;
        justify-content: center;
        cursor: grab;
    }

    .grid-slot.is-dragging .grid-slot-drag {
        cursor: grabbing;
    }

    .grid-slot-grabber {
        width: 2rem;
        height: 0.25rem;
        border-radius: var(--dlabsos-radius-full);
        background: rgb(15 23 42 / 0.2);
        opacity: 0;
        transition:
            opacity 0.16s ease,
            width 0.2s ease,
            background-color 0.15s ease;
    }

    :global(body[data-theme='dark']) .grid-slot-grabber {
        background: rgb(255 255 255 / 0.25);
    }

    .grid-slot:hover .grid-slot-grabber {
        opacity: 1;
    }

    /* .grid-slot prefix outweighs the dark-theme rule above. */
    .grid-slot .grid-slot-drag:hover .grid-slot-grabber,
    .grid-slot.is-dragging .grid-slot-grabber {
        width: 2.75rem;
        background: rgb(var(--dlabsos-blue-rgb) / 0.65);
    }

    /* Round chip straddling the top-right corner so it never covers content; z-index 4 keeps it clickable over resize-corner-ne. */
    .grid-slot-close {
        position: absolute;
        top: -0.55rem;
        right: -0.55rem;
        z-index: 4;
        display: grid;
        place-items: center;
        width: 1.375rem;
        height: 1.375rem;
        padding: 0;
        border: none;
        border-radius: var(--dlabsos-radius-full);
        /* frosted glass: readable over both the card and the wallpaper without a solid disc */
        background: rgb(255 255 255 / 0.14);
        color: rgb(15 23 42 / 0.6);
        box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.4);
        backdrop-filter: blur(8px) saturate(160%);
        opacity: 0;
        transform: scale(0.7);
        cursor: pointer;
        transition:
            opacity 0.16s ease,
            transform 0.22s cubic-bezier(0.34, 1.56, 0.64, 1),
            background-color 0.15s ease,
            color 0.15s ease,
            box-shadow 0.15s ease;
    }

    :global(body[data-theme='dark']) .grid-slot-close {
        background: rgb(255 255 255 / 0.06);
        color: rgb(255 255 255 / 0.75);
        box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.16);
    }

    .grid-slot:hover .grid-slot-close,
    .grid-slot-close:focus-visible {
        opacity: 1;
        transform: scale(1);
    }

    /* .grid-slot prefix outweighs the dark-theme rule above. */
    .grid-slot .grid-slot-close:hover {
        background: var(--dlabsos-danger);
        color: var(--dlabsos-text-on-accent);
        box-shadow: 0 4px 12px -2px rgb(var(--dlabsos-danger-rgb) / 0.55);
        transform: scale(1.08);
    }

    .grid-slot .grid-slot-close:active {
        transform: scale(0.92);
    }

    .grid-slot-close:focus-visible {
        outline: 2px solid rgb(var(--dlabsos-blue-rgb) / 0.6);
        outline-offset: 2px;
    }

    @media (prefers-reduced-motion: reduce) {
        .grid-slot-close {
            transform: none;
            transition: opacity 0.16s ease, background-color 0.15s ease, color 0.15s ease;
        }
    }

    /* Resize handles; corners win over edges where they overlap. */
    .resize-edge,
    .resize-corner {
        position: absolute;
        opacity: 0;
        transition: opacity 0.15s ease;
    }

    .grid-slot:hover .resize-edge,
    .grid-slot:hover .resize-corner {
        opacity: 1;
    }

    .resize-edge {
        z-index: 1;
    }

    .resize-edge-n,
    .resize-edge-s {
        left: 0.7rem;
        right: 0.7rem;
        height: 0.45rem;
        cursor: ns-resize;
    }

    /* Thinner than the other edges so the drag strip right below it stays easy to hit. */
    .resize-edge-n { top: 0; height: 0.25rem; }
    .resize-edge-s { bottom: 0; }

    .resize-edge-e,
    .resize-edge-w {
        top: 0.7rem;
        bottom: 0.7rem;
        width: 0.45rem;
        cursor: ew-resize;
    }

    .resize-edge-e { right: 0; }
    .resize-edge-w { left: 0; }

    /* above the drag strip, so grabbing near a corner always resizes */
    .resize-corner {
        z-index: 3;
        width: 1.1rem;
        height: 1.1rem;
    }

    .resize-corner-nw { top: 0; left: 0; cursor: nwse-resize; }
    .resize-corner-se { bottom: 0; right: 0; cursor: nwse-resize; }
    .resize-corner-ne { top: 0; right: 0; cursor: nesw-resize; }
    .resize-corner-sw { bottom: 0; left: 0; cursor: nesw-resize; }

    .resize-corner-se {
        width: 1.1rem;
        height: 1.1rem;
    }

    .resize-grip {
        position: absolute;
        right: 0.3rem;
        bottom: 0.3rem;
        width: 0.55rem;
        height: 0.55rem;
        border-right: 2px solid rgb(15 23 42 / 0.4);
        border-bottom: 2px solid rgb(15 23 42 / 0.4);
        border-bottom-right-radius: 3px;
        pointer-events: none;
    }

    :global(body[data-theme='dark']) .resize-grip {
        border-color: rgb(255 255 255 / 0.42);
    }
</style>
