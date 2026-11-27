<!-- Desktop app shortcut layer: tiles, selection (click, modifier, rubber band) and multi-drag with grid snap; grid maths lives in ../lib/desktopIcons.js. Rendered inside .desktop-backdrop so it follows Space translateY. -->
<script>
    import { ContextMenu } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';
    import DesktopIcon from './DesktopIcon.svelte';
    import { isEditableTarget } from '../lib/formKeys.js';
    import { cellToRect, cellsInRect, gridMetrics, moveSelection, pointToCell } from '../lib/desktopIcons.js';
    import {
        desktopIcons,
        removeIcon,
        removeIcons,
        saveDesktopIcons,
        selectedIcons,
        clampIconsToGrid,
    } from './desktopIconStore.js';

    export let apps = [];
    export let onLaunch = () => {};
    export let inDock = new Set();
    export let onToggleDock = () => {};
    export let taskbarHeight = 0;
    // Width reserved for the left dock rail, measured by Desktop.svelte (the rail widens to two columns when full).
    export let railWidth = 0;

    let layerEl;
    let viewportW = typeof window !== 'undefined' ? window.innerWidth : 1600;
    let viewportH = typeof window !== 'undefined' ? window.innerHeight : 900;

    $: metrics = gridMetrics({ width: viewportW, height: viewportH, top: taskbarHeight, left: railWidth });
    $: bySlug = new Map(apps.map((a) => [a.slug, a]));
    // Skip shortcuts whose app is gone (plugin uninstalled in another tab).
    $: tiles = $desktopIcons.filter((item) => bySlug.has(item.slug));

    // Re-clamp when space shrinks so icons never end up offscreen.
    $: if (metrics.cols && tiles.length) clampIconsToGrid(metrics);

    const DRAG_THRESHOLD = 5;

    let dragStart = null;
    let dragDelta = { col: 0, row: 0 };
    let dragging = false;

    let band = null;

    // Legacy-mode Svelte only tracks variables named in the template, so the drag state is read here rather than inside a helper; the preview is the exact landing spot, saved once on pointerup.
    $: preview = dragging && (dragDelta.col || dragDelta.row)
        ? new Map(moveSelection($desktopIcons, [...$selectedIcons], dragDelta, metrics).map((i) => [i.slug, i]))
        : null;

    function selectOnly(slug) {
        selectedIcons.set(new Set([slug]));
    }

    function toggle(slug) {
        selectedIcons.update((set) => {
            const next = new Set(set);
            next.has(slug) ? next.delete(slug) : next.add(slug);
            return next;
        });
    }

    function onIconPointerDown(event, item) {
        if (event.button !== 0) return;

        const additive = event.metaKey || event.ctrlKey || event.shiftKey;
        if (additive) {
            toggle(item.slug);
        } else if (!$selectedIcons.has(item.slug)) {
            // Dragging an unselected tile moves only that tile.
            selectOnly(item.slug);
        }

        dragStart = { x: event.clientX, y: event.clientY, col: item.col, row: item.row };
        dragDelta = { col: 0, row: 0 };
        dragging = false;

        window.addEventListener('pointermove', onDragMove);
        window.addEventListener('pointerup', onDragEnd, { once: true });
    }

    function onDragMove(event) {
        if (!dragStart) return;

        if (!dragging) {
            const moved = Math.hypot(event.clientX - dragStart.x, event.clientY - dragStart.y);
            if (moved < DRAG_THRESHOLD) return;
            dragging = true;
        }

        // Delta from the cell under the pointer vs. the grabbed tile's start cell, not accumulated motion, to avoid drift.
        const cell = pointToCell({ x: event.clientX, y: event.clientY }, metrics);
        dragDelta = { col: cell.col - dragStart.col, row: cell.row - dragStart.row };
    }

    function onDragEnd() {
        window.removeEventListener('pointermove', onDragMove);

        if (preview) saveDesktopIcons($desktopIcons.map((item) => preview.get(item.slug) ?? item));

        dragStart = null;
        dragDelta = { col: 0, row: 0 };
        dragging = false;
    }

    // Rubber band starts only when the pointer lands on the layer itself (empty area).
    function onLayerPointerDown(event) {
        if (event.button !== 0 || event.target !== layerEl) return;

        if (!(event.metaKey || event.ctrlKey || event.shiftKey)) selectedIcons.set(new Set());

        band = { x1: event.clientX, y1: event.clientY, x2: event.clientX, y2: event.clientY };
        window.addEventListener('pointermove', onBandMove);
        window.addEventListener('pointerup', onBandEnd, { once: true });
    }

    function onBandMove(event) {
        if (!band) return;
        band = { ...band, x2: event.clientX, y2: event.clientY };
        selectedIcons.set(new Set(cellsInRect(tiles, band, metrics)));
    }

    function onBandEnd() {
        window.removeEventListener('pointermove', onBandMove);
        band = null;
    }

    // Escape with selected icons clears selection; bubble phase without stopPropagation so overlays like Launchpad can swallow their own Escape.
    function onKeydown(event) {
        if ($selectedIcons.size === 0) return;

        if (event.key === 'Escape') {
            selectedIcons.set(new Set());
        } else if ((event.key === 'Delete' || event.key === 'Backspace') && desktopHasFocus(event)) {
            event.preventDefault();
            removeIcons([...$selectedIcons]);
        }
    }

    // Selection outlives focus, so a key pressed while working in a window must never delete shortcuts: only act while an icon or the layer holds focus.
    function desktopHasFocus(event) {
        return !isEditableTarget(event) && !!layerEl?.contains(document.activeElement);
    }

    function menuItems(item) {
        const app = bySlug.get(item.slug);

        return [
            { label: app.name, header: true },
            { label: $t('launchpad.menu.open'), onSelect: () => onLaunch(app) },
            { separator: true },
            {
                label: inDock.has(item.slug) ? $t('launchpad.menu.unpinDock') : $t('launchpad.menu.pinDock'),
                onSelect: () => onToggleDock(app),
            },
            { label: $t('desktopIcons.remove'), danger: true, onSelect: () => removeIcon(item.slug) },
        ];
    }

    $: bandRect = band
        ? {
              left: Math.min(band.x1, band.x2),
              top: Math.min(band.y1, band.y2),
              width: Math.abs(band.x2 - band.x1),
              height: Math.abs(band.y2 - band.y1),
          }
        : null;
</script>

<svelte:window bind:innerWidth={viewportW} bind:innerHeight={viewportH} on:keydown={onKeydown} />

<div
    class="desktop-icons-layer"
    bind:this={layerEl}
    role="presentation"
    tabindex="-1"
    on:pointerdown={onLayerPointerDown}
>
    {#each tiles as item (item.slug)}
        <ContextMenu items={menuItems(item)} triggerClass="desktop-icon-trigger">
            <DesktopIcon
                app={bySlug.get(item.slug)}
                rect={cellToRect(preview?.get(item.slug) ?? item, metrics)}
                selected={$selectedIcons.has(item.slug)}
                onPointerDown={(event) => onIconPointerDown(event, item)}
                onOpen={() => onLaunch(bySlug.get(item.slug))}
            />
        </ContextMenu>
    {/each}

    {#if bandRect}
        <div
            class="desktop-icons-band"
            style:left="{bandRect.left}px"
            style:top="{bandRect.top}px"
            style:width="{bandRect.width}px"
            style:height="{bandRect.height}px"
        ></div>
    {/if}
</div>

<style>
    /* Layer captures the pointer for rubber band on empty wallpaper; bubbling is kept so right-click reaches .desktop. */
    .desktop-icons-layer {
        position: absolute;
        inset: 0;
        z-index: 0;
        outline: none;
    }

    /* Wrapper is removed from layout; otherwise a zero-height div per tile becomes a pointer target and breaks the empty-area check. */
    .desktop-icons-layer :global(.desktop-icon-trigger) {
        display: contents;
    }

    .desktop-icons-band {
        position: absolute;
        border: 1px solid rgb(var(--dlabsos-blue-rgb) / 0.7);
        background: rgb(var(--dlabsos-blue-rgb) / 0.15);
        border-radius: var(--dlabsos-radius-sm);
        pointer-events: none;
    }
</style>
