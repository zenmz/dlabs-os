<script>
    import { onMount, tick } from 'svelte';
    import { t } from '@dlabsos/i18n';
    import { flip } from 'svelte/animate';
    import { spaceTransition, windows, openWindow, focusWindow, restoreWindow, activeSpaceId, goToSpace, exitSpace, centerAllWindows, appIsFocused, hideAllWindowsForApp } from './windowStore.js';
    import { dockHidden, dockOrder, loadDock, saveDockHidden, saveDockOrder, orderApps } from './dockStore.js';
    import { pluginRegistry } from './pluginRegistry.js';
    import { findSystemPackage } from '../lib/systemOperation.js';
    import { loadWidgets, reloadWidgets, widgetSurfaces } from './widgetLoader.js';
    import { widgetLayout, setWidgetHidden, isWidgetHidden, stackRailsRight, railsAreStacked, defaultWidgetLayout, applyWidgetLayout } from './widgetLayoutStore.js';
    import Window from './Window.svelte';
    import Background from './Background.svelte';
    import { LiquidGlassDefs } from '@dlabsos/ui';
    import DockIcon from './DockIcon.svelte';
    import DockContextMenu from './DockContextMenu.svelte';
    import ContextMenu from './ContextMenu.svelte';
    import Launchpad from './Launchpad.svelte';
    import BackgroundPickerDialog from './BackgroundPickerDialog.svelte';
    import ThemeDialog from './ThemeDialog.svelte';
    import './glassStore.js';
    import DialogHost from './DialogHost.svelte';
    import ToastHost from './ToastHost.svelte';
    import PipHost from './PipHost.svelte';
    import WidgetHost from './WidgetHost.svelte';
    import DesktopIcons from './DesktopIcons.svelte';
    import LockScreen from './LockScreen.svelte';
    import LockSettingsDialog from './LockSettingsDialog.svelte';
    import WelcomeWizard from './WelcomeWizard.svelte';
    import WelcomeShowcase from './WelcomeShowcase.svelte';
    import { locked, pinEnabled, lock } from './lockStore.js';
    import { onboarded, featureTourOpen, openFeatureTour, dismissFeatureTour } from './onboardingStore.js';
    import { displayFullscreen, displayFullscreenSupported, toggleDisplayFullscreen, escapeBelongsToFullscreen } from './displayStore.js';
    import { isEditableTarget } from '../lib/formKeys.js';
    import { computeDockLayout, insertionIndex, DOCK_ICON_MAX, DOCK_ICON_MIN } from '../lib/dockLayout.js';
    import { gridMetrics } from '../lib/desktopIcons.js';
    import { addIcon, arrangeIcons, loadDesktopIcons } from './desktopIconStore.js';
    import './themeStore.js';
    import './skinStore.js';
    import './wallpaperTone.js';
    import { appDockState } from './windowFocus.js';

    let apps = [];
    let contextMenu = null;
    let backgroundPickerOpen = false;
    let themeDialogOpen = false;
    let lockSettingsOpen = false;
    let launchpadOpen = false;
    let taskbarVisible = false;
    let taskbarEl;
    let taskbarHeight = 0;
    let dockListEl;

    // Rail degradation order lives in ../lib/dockLayout.js.
    const DOCK_EDGE_MARGIN = 40;
    const DOCK_FADE_SIZE = '1.25rem';

    let dockViewportHeight = typeof window !== 'undefined' ? window.innerHeight : 800;
    let canScrollUp = false;
    let canScrollDown = false;

    function updateDockViewportHeight() {
        dockViewportHeight = window.innerHeight;
    }

    function onDockScroll() {
        if (!dockListEl) return;
        canScrollUp = dockListEl.scrollTop > 0;
        canScrollDown = dockListEl.scrollTop < dockListEl.scrollHeight - dockListEl.clientHeight - 1;
    }

    function buildDockMaskImage(scrollMode, up, down) {
        if (!scrollMode) return 'none';
        const topStop = up ? DOCK_FADE_SIZE : '0px';
        const bottomStop = down ? `calc(100% - ${DOCK_FADE_SIZE})` : '100%';
        return `linear-gradient(to bottom, transparent 0, black ${topStop}, black ${bottomStop}, transparent 100%)`;
    }

    // Draft order drives rendering during a drag so other icons preview-slide before the commit on pointerup.
    let draftOrder = null;
    let dragSlug = null;
    // Recomputed from the pointer on every pointermove (not accumulated deltas) so the icon doesn't jump when its flex slot shifts.
    let dragPosX = 0;
    let dragPosY = 0;
    let dragRaf = 0;

    const DRAG_THRESHOLD = 6;

    $: topZIndex = Math.max(0, ...$windows.filter((w) => !w.minimized).map((w) => w.zIndex));

    // inSpace: a full-screen app is showing; hasFullscreen: at least one exists.
    $: inSpace = $activeSpaceId !== null;
    // Backdrop translates with activeIndex so the whole desktop slides away, not just the window.
    $: fsIds = $windows
        .filter((w) => w.mode === 'fullscreen' && !w.minimized)
        .map((w) => w.id);
    $: activeIndex = Math.max(0, [null, ...fsIds].indexOf($activeSpaceId));
    $: desktopShift = -activeIndex * 100; // vh
    $: if ($activeSpaceId !== undefined && typeof window !== 'undefined') {
        window.scrollTo(0, 0);
    }
    // Dock auto-hides in full-screen and peeks when the pointer touches the left edge.
    let dockPeek = false;

    // The system-settings package is pinned below the divider and excluded from drag-reorder.
    $: baseUserApps = apps.filter((a) => a.slug !== systemApp?.slug);
    $: userApps = orderApps(baseUserApps, draftOrder ?? $dockOrder);
    $: systemApp = findSystemPackage(apps);

    // Rail excludes user-removed apps; Launchpad gets the full list so they can be re-added.
    $: dockApps = userApps.filter((app) => !$dockHidden.includes(app.slug));
    $: inDock = new Set([...dockApps.map((a) => a.slug), ...(systemApp ? [systemApp.slug] : [])]);

    $: dockAvailableHeight = Math.max(DOCK_ICON_MIN, dockViewportHeight - taskbarHeight - DOCK_EDGE_MARGIN);
    $: dockLayout = computeDockLayout({
        appCount: dockApps.length,
        hasSystem: !!systemApp,
        available: dockAvailableHeight,
    });
    $: dockIconSize = dockLayout.icon;
    $: dockGap = dockLayout.gap;
    $: dockCols = dockLayout.cols;
    $: dockScrollMode = dockLayout.scroll;
    $: dockGlyphSize = Math.max(14, Math.round(22 * (dockIconSize / DOCK_ICON_MAX)));
    $: dockMaskImage = buildDockMaskImage(dockScrollMode, canScrollUp, canScrollDown);
    // DOM sizes are only accurate after the next render.
    $: if (dockListEl) { dockApps; systemApp; dockScrollMode; dockCols; tick().then(onDockScroll); }

    // The system-settings package is guarded here and in the controller: it is the only way into System Center from the rail.
    function toggleDock(app) {
        if (app.slug === systemApp?.slug) return;

        const hidden = $dockHidden.includes(app.slug)
            ? $dockHidden.filter((s) => s !== app.slug)
            : [...$dockHidden, app.slug];

        saveDockHidden(hidden);
    }

    // Measured from the DOM after render (tick): the rail has its own gutter and negative margin in scroll mode, so a formula would drift.
    let railWidth = 0;
    $: measureRail(dockIconSize, dockCols, dockScrollMode, dockApps);

    function measureRail() {
        tick().then(() => {
            const rect = dockListEl?.getBoundingClientRect();
            if (rect) railWidth = rect.right;
        });
    }

    function desktopGridMetrics() {
        return gridMetrics({
            width: window.innerWidth,
            height: window.innerHeight,
            top: taskbarHeight,
            left: railWidth,
        });
    }

    function addDesktopIcon(app) {
        addIcon(app.slug, desktopGridMetrics());
    }

    // Press-and-hold drag; a short click below DRAG_THRESHOLD still opens the app.
    const DOCK_ITEM_SELECTOR = '.desktop-dock-flip [data-dock-slug]';

    function onDockPointerDown(event, slug) {
        if (event.button !== 0) return;
        // One active drag at a time; a second pointer (multi-touch) is ignored.
        if (dragSlug !== null) return;

        const startX = event.clientX;
        const startY = event.clientY;
        let thresholdPassed = false;
        let lastPointer = { x: startX, y: startY };
        // Offset from pointerdown to the item's top-left so the item doesn't jump under the cursor.
        let grabOffsetX = 0;
        let grabOffsetY = 0;

        function updateDragPosition(clientX, clientY) {
            const listRect = dockListEl.getBoundingClientRect();
            dragPosX = clientX - listRect.left - grabOffsetX;
            // + scrollTop: item top is relative to the scrollable dock content, not the viewport.
            dragPosY = clientY - listRect.top - grabOffsetY + dockListEl.scrollTop;
        }

        function beginDrag() {
            thresholdPassed = true;
            dragSlug = slug;
            draftOrder = dockApps.map((a) => a.slug);

            const itemEl = dockListEl.querySelector(`.desktop-dock-flip [data-dock-slug="${slug}"]`);
            const itemRect = itemEl.getBoundingClientRect();
            grabOffsetX = startX - itemRect.left;
            grabOffsetY = startY - itemRect.top;
            updateDragPosition(startX, startY);
        }

        function onMove(moveEvent) {
            lastPointer = { x: moveEvent.clientX, y: moveEvent.clientY };

            if (!thresholdPassed) {
                // 2D threshold: horizontal moves to the neighbouring column are valid in the two-column rail.
                const moved = Math.hypot(moveEvent.clientX - startX, moveEvent.clientY - startY);
                if (moved < DRAG_THRESHOLD) return;
                beginDrag();
            }

            updateDragPosition(moveEvent.clientX, moveEvent.clientY);
            cancelAnimationFrame(dragRaf);
            dragRaf = requestAnimationFrame(() => reorderDraft(slug, lastPointer));
        }

        // Also fired by 'click' (capture, once) so the native click after pointerup doesn't open the app.
        function suppressGhostClick(clickEvent) {
            clickEvent.preventDefault();
            clickEvent.stopPropagation();
        }

        function cleanup() {
            window.removeEventListener('pointermove', onMove);
            window.removeEventListener('pointerup', onEnd);
            window.removeEventListener('pointercancel', onEnd);
        }

        function onEnd() {
            cleanup();
            if (!thresholdPassed) return;

            // Flush a pending reorder rAF so the final drop position isn't lost.
            cancelAnimationFrame(dragRaf);
            reorderDraft(slug, lastPointer);

            const finalOrder = draftOrder;
            dragSlug = null;
            draftOrder = null;
            // Slugs removed from the rail go to the tail so dock_order stays intact.
            saveDockOrder([...finalOrder, ...$dockHidden.filter((s) => !finalOrder.includes(s))]);

            // Release after a moment if 'click' never arrives (touch/pen), so it doesn't swallow the next unrelated click.
            window.addEventListener('click', suppressGhostClick, { capture: true, once: true });
            setTimeout(() => window.removeEventListener('click', suppressGhostClick, { capture: true }), 300);
        }

        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onEnd, { once: true });
        window.addEventListener('pointercancel', onEnd, { once: true });
    }

    // Other items are measured from the DOM and insertionIndex() compares X and Y in reading order, so it works for one or two columns.
    function reorderDraft(slug, pointer) {
        if (!dockListEl || !draftOrder) return;

        const rects = Array.from(dockListEl.querySelectorAll(DOCK_ITEM_SELECTOR))
            .filter((el) => el.dataset.dockSlug !== slug)
            .map((el) => el.getBoundingClientRect());

        const targetIndex = insertionIndex(rects, pointer);

        const currentIndex = draftOrder.indexOf(slug);
        if (targetIndex !== currentIndex) {
            const next = draftOrder.filter((s) => s !== slug);
            next.splice(targetIndex, 0, slug);
            draftOrder = next;
        }
    }

    // Reactive: the Rust host loads widget manifests at runtime (`GET /api/widgets`).
    $: gridWidgetSurfaces = $widgetSurfaces.filter((s) => s.kind === 'rail' || s.kind === 'overlay');
    const widgetLabel = (s) => {
        const sub = s.title ?? (gridWidgetSurfaces.filter((o) => o.slug === s.slug).length > 1 ? s.id : null);
        return sub ? `${s.widgetName} \u00b7 ${sub.charAt(0).toUpperCase()}${sub.slice(1)}` : s.widgetName;
    };
    $: hiddenWidgets = gridWidgetSurfaces
        .filter((s) => isWidgetHidden(`${s.slug}:${s.id}`, $widgetLayout))
        .map((s) => ({ key: `${s.slug}:${s.id}`, label: widgetLabel(s) }));

    function openContextMenu(event) {
        // The background menu only applies when the right-click hits the empty desktop background.
        if (event.target.closest('.desktop-window, .desktop-dock, .desktop-taskbar, .desktop-widget-grid, .desktop-icon')) {
            return;
        }
        event.preventDefault();
        contextMenu = { x: event.clientX, y: event.clientY };
    }

    function closeContextMenu() {
        contextMenu = null;
    }

    function openBackgroundPicker() {
        backgroundPickerOpen = true;
    }

    function closeBackgroundPicker() {
        backgroundPickerOpen = false;
    }

    function openThemeDialog() {
        themeDialogOpen = true;
    }

    function closeThemeDialog() {
        themeDialogOpen = false;
    }

    function openLockSettings() {
        lockSettingsOpen = true;
    }

    function closeLockSettings() {
        lockSettingsOpen = false;
    }

    // Launchpad entry points: dock icon, hotkey, desktop right-click, hot corner.
    function openLaunchpad() {
        cancelHotCorner();
        launchpadOpen = true;
    }

    function closeLaunchpad() {
        launchpadOpen = false;
    }

    // Bottom-right hot corner with a ~250ms delay so a passing pointer doesn't open the panel.
    // Not bottom-left: the dock grows down the left edge and collides with the marker pill at ~17 plugins.
    const HOT_CORNER_SIZE = 8;
    const HOT_CORNER_NEAR = 120;
    const HOT_CORNER_DELAY = 250;
    let hotCornerTimer = null;
    let hotCornerNear = false;

    function cancelHotCorner() {
        if (hotCornerTimer) {
            clearTimeout(hotCornerTimer);
            hotCornerTimer = null;
        }
        hotCornerNear = false;
    }

    function updateHotCorner(event) {
        // This listener also runs behind the lock screen/wizard; the hot corner must not open Launchpad there.
        if (launchpadOpen || $locked || !$onboarded) return cancelHotCorner();
        const inCorner =
            event.clientX >= window.innerWidth - HOT_CORNER_SIZE &&
            event.clientY >= window.innerHeight - HOT_CORNER_SIZE;
        // The 'near' zone is larger than the trigger zone and only reveals the marker pill.
        hotCornerNear =
            event.clientX >= window.innerWidth - HOT_CORNER_NEAR &&
            event.clientY >= window.innerHeight - HOT_CORNER_NEAR;

        if (inCorner) {
            if (!hotCornerTimer) hotCornerTimer = setTimeout(openLaunchpad, HOT_CORNER_DELAY);
        } else if (hotCornerTimer) {
            clearTimeout(hotCornerTimer);
            hotCornerTimer = null;
        }
    }

    function onWheel(event) {
        // meta/ctrl + scroll down reveals the taskbar; space switching uses the keyboard, not scroll.
        if (!(event.metaKey || event.ctrlKey)) return;
        if (event.deltaY > 0) taskbarVisible = true;
    }

    const IS_MAC = typeof navigator !== 'undefined' && /Mac/i.test(navigator.userAgentData?.platform ?? navigator.platform ?? '');

    function onKeyDown(event) {
        // Launchpad: F4 or Cmd+Shift+A (Cmd+Space is taken by Spotlight). Checked before the isEditableTarget guard so it works in text fields.
        if (event.key === 'F4' || (event.metaKey && event.shiftKey && (event.key === 'a' || event.key === 'A'))) {
            if ($locked || !$onboarded) return;
            event.preventDefault();
            launchpadOpen = !launchpadOpen;
            return;
        }
        // Browser fullscreen: F11 or Cmd+Shift+F; checked before isEditableTarget like Launchpad.
        if (event.key === 'F11' || (event.metaKey && event.shiftKey && (event.key === 'f' || event.key === 'F'))) {
            if ($locked || !$onboarded) return;
            event.preventDefault();
            toggleDisplayFullscreen();
            return;
        }
        // While Launchpad is open it owns the keyboard.
        if (launchpadOpen) return;
        // Ctrl+Alt+C (Control+Option+C on Mac) re-centres every window, also from text fields; `code` because Option changes `key` on Mac, while off Mac a text field must see a plain c since Windows AltGr+C types ć/©.
        if (event.ctrlKey && event.altKey && !event.metaKey && event.code === 'KeyC' && (IS_MAC || !isEditableTarget(event) || event.key.toLowerCase() === 'c')) {
            if ($locked || !$onboarded) return;
            event.preventDefault();
            centerAllWindows();
            return;
        }
        if (isEditableTarget(event)) return;
        // Cmd+Down / Cmd+Up switches space.
        if (event.metaKey && event.key === 'ArrowDown') { event.preventDefault(); goToSpace(1); }
        else if (event.metaKey && event.key === 'ArrowUp') { event.preventDefault(); goToSpace(-1); }
        // Esc used by the browser to exit fullscreen must not also close the space.
        else if (event.key === 'Escape' && escapeBelongsToFullscreen()) { return; }
        // Esc in a space returns to the desktop.
        else if (event.key === 'Escape' && $activeSpaceId !== null) { exitSpace(); }
    }

    // Reveal the dock when the pointer touches the left edge (full-screen only).
    function onPointerMove(event) {
        updateHotCorner(event);
        if ($activeSpaceId === null) { if (dockPeek) dockPeek = false; return; }
        if (dockPeek) {
            const rect = dockListEl?.getBoundingClientRect();
            if (rect && event.clientX > rect.right + 24) dockPeek = false;
        } else if (event.clientX <= 6) {
            dockPeek = true;
        }
    }

    function onGlobalPointerDown(event) {
        if (taskbarVisible && taskbarEl && !taskbarEl.contains(event.target)) {
            taskbarVisible = false;
        }
    }

    // Boot only once onboarded and unlocked so desktop content isn't loaded behind the wizard/lock screen.
    let booted = false;
    let isLocked = true;
    let isOnboarded = false;
    async function maybeBoot() {
        if (booted || isLocked || !isOnboarded) return;
        booted = true;
        const [manifests] = await Promise.all([pluginRegistry.load(), loadWidgets(), loadDock(), loadDesktopIcons()]);
        apps = manifests;
    }

    async function refreshPackages() {
        const [manifests] = await Promise.all([pluginRegistry.reload(), reloadWidgets(), loadDock()]);
        apps = manifests;
    }

    onMount(() => {
        const unsubLock = locked.subscribe((v) => { isLocked = v; maybeBoot(); });
        const unsubOnb = onboarded.subscribe((v) => { isOnboarded = v; maybeBoot(); });

        window.addEventListener('wheel', onWheel, { passive: true });
        window.addEventListener('pointerdown', onGlobalPointerDown, true);
        window.addEventListener('keydown', onKeyDown);
        window.addEventListener('pointermove', onPointerMove, { passive: true });
        window.addEventListener('resize', updateDockViewportHeight);
        window.addEventListener('dlabs:packages-changed', refreshPackages);
        return () => {
            cancelHotCorner();
            unsubLock();
            unsubOnb();
            window.removeEventListener('wheel', onWheel);
            window.removeEventListener('pointerdown', onGlobalPointerDown, true);
            window.removeEventListener('keydown', onKeyDown);
            window.removeEventListener('pointermove', onPointerMove);
            window.removeEventListener('resize', updateDockViewportHeight);
            window.removeEventListener('dlabs:packages-changed', refreshPackages);
        };
    });

    function launch(app) {
        if (app.link) {
            window.location.href = app.link;
            return;
        }
        openWindow({ pluginSlug: app.slug, title: app.name, width: app.width, height: app.height });
    }

    // Dock only (Launchpad and desktop shortcuts keep plain launch): clicking the app already in front minimizes it, like a taskbar.
    function dockClick(app) {
        if (!app.link && appIsFocused(app.slug)) {
            hideAllWindowsForApp(app.slug);
            return;
        }
        launch(app);
    }

    function selectFromTaskbar(win) {
        if (win.minimized) {
            restoreWindow(win.id);
        } else if (win.mode === 'fullscreen') {
            activeSpaceId.set(win.id); // switch to its space
            focusWindow(win.id);
        } else {
            activeSpaceId.set(null);
            focusWindow(win.id);
        }
        taskbarVisible = false;
    }
</script>

{#if !$onboarded}
    <WelcomeWizard />
{:else if $locked}
    <LockScreen />
{:else}
<div class="desktop" on:contextmenu={openContextMenu}>
    <!-- Backdrop = space page 0 (wallpaper + widgets); it shifts with windows so switching reads as a space change. -->
    <div
        class="desktop-backdrop"
        class:is-zoom-enter={$spaceTransition === 'enter'}
        class:is-zoom-exit={$spaceTransition === 'exit'}
        style:--space-shift="{desktopShift}vh"
        style:transform={desktopShift !== 0 ? `translateY(${desktopShift}vh)` : null}
    >
        <Background />

        <!-- Desktop app shortcuts: inside the backdrop so they slide with it, before WidgetHost so widgets win on overlap. -->
        <DesktopIcons
            apps={[...userApps, ...(systemApp ? [systemApp] : [])]}
            onLaunch={launch}
            {inDock}
            onToggleDock={toggleDock}
            {taskbarHeight}
            {railWidth}
        />

        <!-- All package widget surfaces (rail, overlay, window), mounted via WidgetHost. -->
        <WidgetHost />
    </div>

    <LiquidGlassDefs />

    {#if $featureTourOpen}
        <WelcomeShowcase on:close={dismissFeatureTour} />
    {/if}

    {#if contextMenu}
        <ContextMenu
            x={contextMenu.x}
            y={contextMenu.y}
            onClose={closeContextMenu}
            onOpenLaunchpad={openLaunchpad}
            onChangeBackground={openBackgroundPicker}
            onChangeTheme={openThemeDialog}
            {hiddenWidgets}
            onShowWidget={(key) => setWidgetHidden(key, false)}
            widgetsStacked={railsAreStacked(gridWidgetSurfaces, $widgetLayout)}
            onStackWidgets={() => applyWidgetLayout(stackRailsRight(gridWidgetSurfaces, $widgetLayout))}
            onTidyWidgets={() => applyWidgetLayout(defaultWidgetLayout($widgetLayout))}
            onLock={$pinEnabled ? lock : null}
            onLockSettings={openLockSettings}
            onArrangeIcons={() => arrangeIcons(desktopGridMetrics())}
            onOpenWelcomeTour={openFeatureTour}
        />
    {/if}

    {#if lockSettingsOpen}
        <LockSettingsDialog onClose={closeLockSettings} />
    {/if}

    {#if backgroundPickerOpen}
        <BackgroundPickerDialog onClose={closeBackgroundPicker} />
    {/if}

    {#if themeDialogOpen}
        <ThemeDialog onClose={closeThemeDialog} />
    {/if}

    <DialogHost />
    <ToastHost />
    <PipHost />

    {#if launchpadOpen}
        <!-- Outside .desktop-backdrop: it translates on space change and would drag the panel out of the viewport. -->
        <!-- Full list, not `dockApps`: removed apps are re-added from here. -->
        <Launchpad
            apps={[...userApps, ...(systemApp ? [systemApp] : [])]}
            onLaunch={launch}
            onClose={closeLaunchpad}
            {inDock}
            onToggleDock={toggleDock}
            onAddToDesktop={addDesktopIcon}
        />
    {/if}

    <!-- Bottom-right hot corner marker: faint on approach, hidden in a full-screen space like the dock. -->
    <button
        class="desktop-hotcorner"
        class:is-near={hotCornerNear && !launchpadOpen && !inSpace}
        type="button"
        aria-label={$t('desktop.openLaunchpad')}
        on:click={openLaunchpad}
    >{$t('desktop.applications')}</button>

    <div
        class="desktop-windows-layer"
        style={taskbarVisible ? `clip-path: inset(${taskbarHeight}px 0 0 0);` : ''}
    >
        {#each $windows as win (win.id)}
            <Window {win} />
        {/each}
    </div>

    {#if $windows.length > 0}
        <div class="desktop-taskbar" class:is-visible={taskbarVisible} bind:this={taskbarEl} bind:clientHeight={taskbarHeight}>
            {#each $windows as win (win.id)}
                <button
                    class="desktop-taskbar-item"
                    class:is-minimized={win.minimized}
                    class:is-active={!win.minimized && win.zIndex === topZIndex}
                    on:click={() => selectFromTaskbar(win)}
                >
                    {win.title}
                </button>
            {/each}
        </div>
    {/if}

    <div
        class="desktop-dock"
        class:is-space={inSpace}
        class:is-peek={dockPeek}
        class:is-scrolling={dockScrollMode}
        bind:this={dockListEl}
        on:scroll={onDockScroll}
        style:--dock-icon-size="{dockIconSize}px"
        style:--dock-gap="{dockGap}px"
        style:--dock-cols={dockCols}
        style:max-height={dockScrollMode ? `${dockAvailableHeight}px` : ''}
        style:mask-image={dockMaskImage}
        style:-webkit-mask-image={dockMaskImage}
    >
        <!-- Launchpad icon: pinned atop the dock outside .desktop-dock-flip, so no drag-reorder and not in dock_order. -->
        <DockIcon
            icon="layout-grid"
            name={$t('desktop.applications')}
            slug="launchpad"
            glyphSize={dockGlyphSize}
            onClick={openLaunchpad}
        />
        <div class="desktop-dock-divider"></div>

        {#each dockApps as app (app.slug)}
            <div
                class="desktop-dock-flip"
                class:is-dragging={app.slug === dragSlug}
                animate:flip={{ duration: app.slug === dragSlug ? 0 : 180 }}
                style:left={app.slug === dragSlug ? `${dragPosX}px` : ''}
                style:top={app.slug === dragSlug ? `${dragPosY}px` : ''}
            >
                <DockContextMenu
                    app={app}
                    onRemoveFromDock={toggleDock}
                    onAddToDesktop={addDesktopIcon}
                    let:menuOpen
                >
                    <DockIcon
                        icon={app.icon ?? 'app-window'}
                        name={app.name}
                        slug={app.slug}
                        dragging={app.slug === dragSlug}
                        state={appDockState($windows, $activeSpaceId, app.slug)}
                        {menuOpen}
                        glyphSize={dockGlyphSize}
                        onClick={() => dockClick(app)}
                        onPointerDown={(event) => onDockPointerDown(event, app.slug)}
                    />
                </DockContextMenu>
            </div>
        {/each}

        {#if dockApps.length === 0}
            <span class="desktop-dock-empty">{$t('dock.empty')}</span>
        {/if}

        <!-- System group: fullscreen + settings share one divider; they are desktop controls, not reorderable apps. -->
        {#if displayFullscreenSupported || systemApp}
            <div class="desktop-dock-divider"></div>
            <div class="desktop-dock-system">
                {#if displayFullscreenSupported}
                    <DockIcon
                        icon={$displayFullscreen ? 'minimize' : 'maximize'}
                        name={$displayFullscreen ? $t('desktop.exitFullscreen') : $t('desktop.fullscreen')}
                        slug="fullscreen"
                        glyphSize={dockGlyphSize}
                        onClick={toggleDisplayFullscreen}
                    />
                {/if}
                {#if systemApp}
                    <DockContextMenu app={systemApp} onAddToDesktop={addDesktopIcon} let:menuOpen>
                        <DockIcon icon={systemApp.icon ?? 'settings'} name={systemApp.name} slug={systemApp.slug} state={appDockState($windows, $activeSpaceId, systemApp.slug)} {menuOpen} glyphSize={dockGlyphSize} onClick={() => launch(systemApp)} />
                    </DockContextMenu>
                {/if}
            </div>
        {/if}
    </div>
</div>
{/if}

<style>
    .desktop {
        position: fixed;
        inset: 0;
        overflow: clip;
        /* Shows through the strip the backdrop uncovers while it slides */
        background: #eaf0f6;
    }

    :global(body.desktop-body[data-theme='dark']) .desktop {
        background: #0a0e14;
    }

    /* Backdrop as space page 0; same easing as .desktop-window so they move in sync. */
    .desktop-backdrop {
        position: absolute;
        inset: 0;
        transform: none;
        transition: transform 600ms cubic-bezier(0.32, 0.72, 0, 1);
    }

    /* Full-screen enter: jump after the window has zoomed over the desktop; exit: jump now so the shrinking window lands on it */
    .desktop-backdrop.is-zoom-enter { transition: transform 0s 350ms; }
    .desktop-backdrop.is-zoom-exit { transition: none; }

    .desktop-windows-layer {
        position: fixed;
        inset: 0;
        /* Inactive space windows slide off-viewport; clip to avoid scroll. */
        overflow: clip;
        /* Window z-order is set inline inside this stacking context; pointer-events:none keeps empty areas from blocking widgets, .desktop-window re-enables it. */
        pointer-events: none;
        z-index: 5;
    }

    /* Grid so a second column appears when one doesn't fit (computeDockLayout); divider, Launchpad icon and the system-settings icon span a full row. */
    .desktop-dock {
        position: fixed;
        top: 50%;
        left: 1.25rem;
        transform: translateY(-50%);
        z-index: 10;
        isolation: isolate;
        display: grid;
        grid-template-columns: repeat(var(--dock-cols, 1), auto);
        justify-items: center;
        align-content: start;
        gap: var(--dock-gap, 0.85rem);
        padding: 0.55rem;
        border-radius: var(--dlabsos-radius-xl);
        transition: transform 0.28s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.28s ease;
    }

    /* Single shared backdrop layer keeps GPU rasterization off individual dock icons. */
    .desktop-dock::before {
        content: '';
        position: absolute;
        inset: 0;
        z-index: -1;
        border-radius: inherit;
        background: var(--dlabsos-liquid-tint);
        -webkit-backdrop-filter: var(--dlabsos-liquid-blur);
        backdrop-filter: var(--dlabsos-liquid-blur);
        filter: var(--dlabsos-liquid-filter);
        border: 1px solid var(--dlabsos-surface-border);
        box-shadow: var(--dlabsos-liquid-shine), var(--dlabsos-liquid-shadow);
        pointer-events: none;
    }

    .desktop-dock.is-scrolling::before {
        inset: 0 0.2rem;
    }

    @media (prefers-reduced-transparency: reduce) {
        .desktop-dock::before {
            background: var(--dlabsos-surface-strong);
            -webkit-backdrop-filter: none;
            backdrop-filter: none;
            filter: none;
            box-shadow: var(--dlabsos-shadow-md);
        }
    }

    /* Direct rail children that aren't app tiles span a full row. */
    .desktop-dock > :global(.desktop-dock-item),
    .desktop-dock > :global(.dockmenu-trigger),
    .desktop-dock-divider,
    .desktop-dock-empty {
        grid-column: 1 / -1;
    }

    /* Shrink-then-scroll: when min icon+gap still overflows, the dock scrolls with a mask-image fade at the ends. */
    .desktop-dock.is-scrolling {
        overflow-y: auto;
        overflow-x: hidden;
        /* Scrollbar hidden: the fade mask signals more content, and a thin scrollbar would clip icon edges. */
        scrollbar-width: none;
        /* Horizontal gutter keeps hover translateX + box-shadow from clipping; the negative margin keeps the dock's visual position unchanged. */
        padding-inline: 0.75rem;
        margin-inline: -0.75rem;
    }

    .desktop-dock.is-scrolling::-webkit-scrollbar {
        display: none;
    }

    /* Full-screen space: dock slides off the left edge and returns on is-peek. */
    .desktop-dock.is-space {
        transform: translate(calc(-100% - 1.25rem), -50%);
        opacity: 0;
        pointer-events: none;
    }

    .desktop-dock.is-space.is-peek {
        transform: translateY(-50%);
        opacity: 1;
        pointer-events: auto;
    }

    /* While dragging, the icon leaves the flow (absolute within .desktop-dock) so style:left/top follow the pointer. */
    .desktop-dock-flip.is-dragging {
        position: absolute;
        z-index: 20;
    }

    .desktop-dock-empty {
        font-size: 0.65rem;
        color: var(--dlabsos-text-muted);
        text-align: center;
        max-width: 4.5rem;
    }

    /* Divider between user plugins (above) and system apps (below). */
    .desktop-dock-divider {
        width: 1.5rem;
        height: 1px;
        background: var(--dlabsos-surface-border);
    }

    /* System group follows the dock columns; the wrapper fills the row, children sit side by side. */
    .desktop-dock-system {
        grid-column: 1 / -1;
        display: grid;
        grid-template-columns: repeat(var(--dock-cols, 1), auto);
        justify-items: center;
        gap: var(--dock-gap, 0.85rem);
    }

    /* Bottom-right hot corner to Launchpad; always in the DOM but nearly invisible until the pointer approaches. */
    .desktop-hotcorner {
        position: fixed;
        right: var(--dlabsos-space-4);
        bottom: var(--dlabsos-space-4);
        z-index: 60;
        padding: var(--dlabsos-space-1) var(--dlabsos-space-3);
        border-radius: var(--dlabsos-radius-full);
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-surface-soft);
        color: var(--dlabsos-text-muted);
        font-size: var(--dlabsos-fs-xs);
        cursor: pointer;
        opacity: 0;
        pointer-events: none;
        transform: translateY(4px);
        transition: opacity 200ms ease, transform 200ms ease;
    }

    .desktop-hotcorner.is-near {
        opacity: 1;
        pointer-events: auto;
        transform: none;
    }

    /* Also a valid Tab target, so it must be visible when focused. */
    .desktop-hotcorner:focus-visible {
        opacity: 1;
        pointer-events: auto;
        transform: none;
        outline: 2px solid var(--dlabsos-blue);
        outline-offset: 2px;
    }

    .desktop-taskbar {
        position: fixed;
        top: 0;
        left: 0;
        right: 0;
        width: 100%;
        z-index: 50;
        box-sizing: border-box;
        display: flex;
        align-items: center;
        justify-content: center;
        gap: 0.4rem;
        padding: 0.55rem 1rem;
        border-bottom: 1px solid var(--dlabsos-divider);
        background: var(--dlabsos-surface-soft);
        backdrop-filter: blur(4px) saturate(160%);
        box-shadow: 0 8px 24px -8px rgb(15 23 42 / 0.35);
        opacity: 0;
        pointer-events: none;
        transform: translateY(-100%);
        transition: opacity 0.16s ease, transform 0.16s ease;
    }

    .desktop-taskbar.is-visible {
        opacity: 1;
        pointer-events: auto;
        transform: translateY(0);
    }

    .desktop-taskbar-item {
        font-size: 0.75rem;
        font-weight: 500;
        color: var(--dlabsos-text);
        border: none;
        border-radius: var(--dlabsos-radius-md);
        padding: 0.3rem 0.65rem;
        background: transparent;
        cursor: pointer;
    }

    .desktop-taskbar-item.is-active {
        background: rgb(var(--dlabsos-blue-rgb) / 0.18);
        box-shadow: inset 0 0 0 1px rgb(var(--dlabsos-blue-rgb) / 0.35);
    }

    .desktop-taskbar-item.is-minimized {
        color: var(--dlabsos-text-muted);
    }
</style>
