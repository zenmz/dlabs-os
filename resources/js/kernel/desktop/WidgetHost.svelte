<script>
    // Renders rail/overlay widget surfaces on a 24x14 virtual grid spanning the desktop; `window` surfaces are mounted by Window.svelte.
    // Only `overlay` surfaces get resize handles; `.grid-slot` stretches to the reserved colSpan/rowSpan so render size matches the size used for collision detection (findFreeSlot).
    import { onDestroy, onMount, mount as mountComponent, unmount as unmountComponent } from 'svelte';
    import GripVertical from '@lucide/svelte/icons/grip-vertical';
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
        layoutFor,
        minSpanFor,
        hasSavedPosition,
        clampToGrid,
        rectsOverlap,
        findFreeSlot,
    } from './widgetLayoutStore.js';

    const byOrder = (a, b) => (a.order ?? 0) - (b.order ?? 0);
    $: surfaces = $widgetSurfaces;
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
    $: visibleSurfaces = gridSurfaces.filter((s) => !coreBlocked.has(s.slug));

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

    function startDrag(event, s) {
        event.preventDefault();
        if (!gridEl) return;

        const key = keyOf(s);
        const layout = layoutFor(key, s, $widgetLayout);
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
        const layout = layoutFor(key, s, $widgetLayout);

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

        let { col, row, colSpan, rowSpan } = resizeStart;

        if (resizeDir.includes('e')) colSpan = resizeStart.colSpan + dCol;
        if (resizeDir.includes('s')) rowSpan = resizeStart.rowSpan + dRow;
        if (resizeDir.includes('w')) {
            colSpan = resizeStart.colSpan - dCol;
            col = resizeStart.col + dCol;
        }
        if (resizeDir.includes('n')) {
            rowSpan = resizeStart.rowSpan - dRow;
            row = resizeStart.row + dRow;
        }

        // On hitting the minimum, pull back the moved edge so the opposite edge stays put.
        if (colSpan < resizeMinSpan.minColSpan) {
            if (resizeDir.includes('w')) col -= resizeMinSpan.minColSpan - colSpan;
            colSpan = resizeMinSpan.minColSpan;
        }
        if (rowSpan < resizeMinSpan.minRowSpan) {
            if (resizeDir.includes('n')) row -= resizeMinSpan.minRowSpan - rowSpan;
            rowSpan = resizeMinSpan.minRowSpan;
        }

        col = Math.max(0, col);
        row = Math.max(0, row);
        if (col + colSpan > GRID_COLS) colSpan = GRID_COLS - col;
        if (row + rowSpan > GRID_ROWS) rowSpan = GRID_ROWS - row;

        // Resolve collisions live, same reason as drag.
        resizeBox = resolveResizeCollision({ col, row, colSpan, rowSpan }, otherRects(resizeKey));
    }

    // On collision shrink first (down to the minimum), then findFreeSlot, which may allow overlap as a last resort.
    function resolveResizeCollision(box, others) {
        let { col, row, colSpan, rowSpan } = box;
        while (
            others.some((o) => rectsOverlap({ col, row, colSpan, rowSpan }, o)) &&
            (colSpan > resizeMinSpan.minColSpan || rowSpan > resizeMinSpan.minRowSpan)
        ) {
            if (colSpan > resizeMinSpan.minColSpan) colSpan -= 1;
            if (rowSpan > resizeMinSpan.minRowSpan) rowSpan -= 1;
        }
        const resolved = findFreeSlot({ col, row }, { colSpan, rowSpan }, others);
        return { col: resolved.col, row: resolved.row, colSpan, rowSpan };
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
                <button
                    type="button"
                    class="grid-slot-handle"
                    aria-label={$t('widgetHost.move', { name: s.widgetName })}
                    title={$t('widgetHost.drag')}
                    on:pointerdown={(e) => startDrag(e, s)}
                >
                    <GripVertical size={14} strokeWidth={2} aria-hidden="true" />
                </button>
                <div class="desktop-widget-slot" use:surface={s}></div>

                {#if s.kind === 'overlay'}
                    <div class="resize-edge resize-edge-n" on:pointerdown={(e) => startResize(e, 'n', s)}></div>
                    <div class="resize-edge resize-edge-s" on:pointerdown={(e) => startResize(e, 's', s)}></div>
                    <div class="resize-edge resize-edge-e" on:pointerdown={(e) => startResize(e, 'e', s)}></div>
                    <div class="resize-edge resize-edge-w" on:pointerdown={(e) => startResize(e, 'w', s)}></div>
                    <div class="resize-corner resize-corner-nw" on:pointerdown={(e) => startResize(e, 'nw', s)}></div>
                    <div class="resize-corner resize-corner-ne" on:pointerdown={(e) => startResize(e, 'ne', s)}></div>
                    <div class="resize-corner resize-corner-sw" on:pointerdown={(e) => startResize(e, 'sw', s)}></div>
                    <div class="resize-corner resize-corner-se" on:pointerdown={(e) => startResize(e, 'se', s)}></div>
                {/if}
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

    /* Drag grip, hidden until the slot is hovered; z-index 3 keeps it clickable over resize-corner-ne. */
    .grid-slot-handle {
        position: absolute;
        top: 0.25rem;
        right: 0.25rem;
        z-index: 3;
        display: flex;
        align-items: center;
        justify-content: center;
        width: 1.5rem;
        height: 1.5rem;
        padding: 0;
        border: 1px solid var(--dlabsos-surface-border);
        border-radius: var(--dlabsos-radius-sm);
        background: var(--dlabsos-surface-strong);
        color: var(--dlabsos-text);
        opacity: 0;
        cursor: grab;
        transition: opacity 0.15s ease;
    }

    .grid-slot:hover .grid-slot-handle,
    .grid-slot-handle:active {
        opacity: 0.8;
    }

    .grid-slot-handle:active {
        cursor: grabbing;
    }

    /* Resize handle, rendered only for overlay surfaces; corners win over edges where they overlap. */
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

    .resize-edge-n { top: 0; }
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

    .resize-corner {
        z-index: 2;
        width: 0.9rem;
        height: 0.9rem;
    }

    .resize-corner-nw { top: 0; left: 0; cursor: nwse-resize; }
    .resize-corner-se { bottom: 0; right: 0; cursor: nwse-resize; }
    .resize-corner-ne { top: 0; right: 0; cursor: nesw-resize; }
    .resize-corner-sw { bottom: 0; left: 0; cursor: nesw-resize; }
</style>
