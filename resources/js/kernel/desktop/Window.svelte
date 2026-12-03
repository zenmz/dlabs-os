<script>
    import { mount as mountComponent, unmount as unmountComponent, onMount, onDestroy, tick } from 'svelte';
    import { flipFrom, toTarget, windowClose, windowOpen } from './windowMotion.js';
    import { activeSpaceId, spaceTransition, closeWindow, focusWindow, moveWindow, openWindow, resizeWindowFromEdge, saveWindowLayout, setGestureActive, setInspectorChrome, toggleFullscreen, toggleMinimize, toggleZoom, windows } from './windowStore.js';
    import { loadPlugin } from './pluginLoader.js';
    import { findWindowSurface, loadWidget, reloadWidgets, widgetsReady } from './widgetLoader.js';
    import { buildCtx } from '../sdk/buildCtx.js';
    import { pluginRegistry } from './pluginRegistry.js';
    import { license } from '../license/client.js';
    import { CORE_PRODUCT_ID, isCoreGateArmed, isRecoverySurface } from '../license/restrictedShell.js';
    import { gateOrNull } from '../license/gateManifest.js';
    import LicenseGate from './LicenseGate.svelte';
    import { closeDialogsForWindow } from './dialogStore.js';
    import { clearPipForWindow } from './pipStore.js';
    import { clearChromeForWindow, closeInspectorByUser, windowChromes } from './windowChromeStore.js';
    import { WindowChrome } from '@dlabsos/ui';
    import { locale, ensureCatalog, tSync } from '@dlabsos/i18n';
    import { get } from 'svelte/store';

    // Built-in windows come from widget packages; BUILTIN_LOADERS is an empty fallback
    const BUILTIN_LOADERS = {};

    export let win;

    $: chrome = $windowChromes.find((c) => c.windowId === win.id) ?? null;

    // Mark gesture active so other tabs' broadcasts don't jerk the width; commit once on pointerup
    function onInspectorResize({ width, commit }) {
        setGestureActive(!commit);
        setInspectorChrome(win.id, { width }, { commit });
    }

    $: topZIndex = Math.max(0, ...$windows.filter((w) => !w.minimized).map((w) => w.zIndex));
    $: isFocused = !win.minimized && win.zIndex === topZIndex;
    $: isFullscreen = win.mode === 'fullscreen';
    // Spaces as vertical pages [desktop, app1, ...]; each window shifts by its page offset
    $: fsIds = $windows
        .filter((w) => w.mode === 'fullscreen' && !w.minimized)
        .map((w) => w.id);
    $: activeIndex = Math.max(0, [null, ...fsIds].indexOf($activeSpaceId));
    // Normal/zoom = page 0; full-screen = 1..N; a child follows its full-screen parent's page
    $: parentWin = win.parentWindowId ? $windows.find((w) => w.id === win.parentWindowId) : null;
    $: myIndex = isFullscreen
        ? fsIds.indexOf(win.id) + 1
        : parentWin && parentWin.mode === 'fullscreen'
            ? fsIds.indexOf(parentWin.id) + 1
            : 0;
    $: spaceShift = (myIndex - activeIndex) * 100; // vh
    // Off-screen pages are inert
    $: spaceInert = spaceShift !== 0;

    let bodyEl;
    // Can unmount while onMount still awaits: applyServerState() replaces the window list
    let destroyed = false;
    let pluginModule;
    // Kept separately: bodyEl may already be unbound during onDestroy
    let pluginContainer;
    let builtinInstance;
    let widgetBundle;
    let widgetSurfaceId;
    let licenseGateInstance;
    let dragging = false;
    let dragOffset = { x: 0, y: 0 };
    let resizing = false;
    let resizeDir = null;
    let resizeStart = { x: 0, y: 0, width: 0, height: 0, left: 0, top: 0 };

    // Minimize flies to the dock icon (or the opening widget); transform + opacity only
    let rootEl;
    let prevMinimized = win.minimized;
    let hiddenNow = win.minimized;
    let motion = null;

    function dockTargetRect() {
        const slug = win.pluginSlug ?? '';
        const el =
            document.querySelector(`[data-dock-slug="${CSS.escape(slug)}"]`) ??
            document.querySelector(`[data-window-source="${CSS.escape(slug)}"]`) ??
            document.querySelector('.desktop-dock');
        return el?.getBoundingClientRect() ?? null;
    }

    function openOrigin() {
        const target = dockTargetRect();
        if (!target) return 'center';
        const x = ((target.left + target.width / 2 - win.x) / win.width) * 100;
        const y = ((target.top + target.height / 2 - win.y) / win.height) * 100;
        return `${x}% ${y}%`;
    }

    $: if (win.minimized !== prevMinimized) {
        prevMinimized = win.minimized;
        handleMinimizedChange(win.minimized);
    }

    async function handleMinimizedChange(toMinimized) {
        motion?.cancel();
        const target = dockTargetRect();
        if (toMinimized) {
            const anim = (motion = toTarget(rootEl, target));
            if (anim) await anim.finished.catch(() => {});
            if (motion !== anim || !win.minimized) return;
            hiddenNow = true;
            anim?.cancel();
        } else {
            hiddenNow = false;
            await tick();
            const anim = (motion = toTarget(rootEl, target, { reverse: true }));
            if (anim) await anim.finished.catch(() => {});
            if (motion === anim) anim?.cancel();
        }
    }

    // Full-screen enter/exit: FLIP from the old rect, geometry itself changes instantly
    let prevMode = win.mode;
    $: if (win.mode !== prevMode) {
        prevMode = win.mode;
        const from = rootEl?.getBoundingClientRect();
        tick().then(() => { if (!hiddenNow) flipFrom(rootEl, from); });
    }

    // CORE license gate; applies to all windows except the recovery surface
    async function coreGateOrNull(slug) {
        if (await isRecoverySurface(slug)) return null;
        if (!(await isCoreGateArmed())) return null;
        const decision = await license.require(CORE_PRODUCT_ID);
        return decision.allowed ? null : decision;
    }

    // Checks `destroyed`, not `!bodyEl`: a missing bodyEl on a live component is a real defect
    function dibatalkan() {
        return destroyed;
    }

    function mountLicenseGate(productId, decision) {
        licenseGateInstance = mountComponent(LicenseGate, {
            target: bodyEl,
            props: {
                productId,
                decision,
                openMarket: (pid) => openWindow({ pluginSlug: 'dmarket', args: { product_id: pid } }),
            },
        });
    }

    onMount(async () => {
        try {
            // 0) Core gate comes before per-package gates
            const coreDecision = await coreGateOrNull(win.pluginSlug);
            if (dibatalkan()) return;
            if (coreDecision) {
                mountLicenseGate(CORE_PRODUCT_ID, coreDecision);
                return;
            }
            // 1) Widget package window surface
            await widgetsReady();
            if (dibatalkan()) return;
            let winSurface = findWindowSurface(win.pluginSlug);
            if (!winSurface) {
                await reloadWidgets();
                if (dibatalkan()) return;
                winSurface = findWindowSurface(win.pluginSlug);
            }
            if (winSurface) {
                const gateDecision = await gateOrNull(winSurface.license);
                if (dibatalkan()) return;
                if (gateDecision) {
                    mountLicenseGate(winSurface.license.product_id, gateDecision);
                    return;
                }
                const [bundle] = await Promise.all([
                    loadWidget(winSurface.slug),
                    ensureCatalog(winSurface.slug, get(locale)),
                ]);
                if (dibatalkan()) return;
                widgetBundle = bundle;
                widgetSurfaceId = winSurface.id;
                widgetBundle.mountSurface(
                    winSurface.id,
                    bodyEl,
                    buildCtx({ slug: winSurface.slug, kind: 'window', dialogKey: win.id, windowId: win.id, surfaceId: winSurface.id, apiBase: winSurface.apiBase, args: win.args ?? null, manifest: winSurface }),
                );
                return;
            }
            // 2) Fallback: built-in window not yet a widget package
            const builtinLoader = BUILTIN_LOADERS[win.pluginSlug];
            if (builtinLoader) {
                const mod = await builtinLoader();
                if (dibatalkan()) return;
                builtinInstance = mountComponent(mod.default, { target: bodyEl });
                return;
            }
            // 3) Dock plugin manifest gating; awaited because getManifest() returns null both for unknown and unloaded registry
            const registrySiap = await pluginRegistry.ready();
            if (dibatalkan()) return;
            if (!registrySiap) {
                // Undecidable must not pass: guessing "not required" is how this gate gets bypassed
                mountLicenseGate(null, {
                    product_id: null, status: 'absent', allowed: false,
                    reason_code: 'daftar-plugin-tak-terjangkau', trial: null,
                });
                return;
            }
            let pluginManifest = pluginRegistry.getManifest(win.pluginSlug);
            if (!pluginManifest) {
                await pluginRegistry.reload();
                if (dibatalkan()) return;
                pluginManifest = pluginRegistry.getManifest(win.pluginSlug);
            }
            const gateDecision = await gateOrNull(pluginManifest?.license);
            if (dibatalkan()) return;
            if (gateDecision) {
                mountLicenseGate(pluginManifest?.license?.product_id ?? null, gateDecision);
                return;
            }
            // Set pluginModule only after the last gate (onDestroy unmounts it); loaded in parallel with ensureCatalog()
            const [modul] = await Promise.all([
                loadPlugin(win.pluginSlug),
                ensureCatalog(win.pluginSlug, get(locale)),
            ]);
            if (dibatalkan()) return;
            pluginModule = modul;
            pluginContainer = bodyEl;
            pluginModule.mount(bodyEl, buildCtx({
                slug: win.pluginSlug,
                kind: 'window',
                dialogKey: win.id,
                windowId: win.id,
                apiBase: `/api/plugins/${win.pluginSlug}`,
                args: win.args ?? null,
                manifest: pluginManifest,
            }));
        } catch (err) {
            // Mid-wait teardown is handled by `dibatalkan()`; anything here is a real load failure, and a missing bodyEl must surface
            if (bodyEl) bodyEl.textContent = tSync('window.loadFailed', { message: err.message });
            else console.error(`[window ${win.pluginSlug}] failed to load:`, err);
        }
    });

    onDestroy(() => {
        destroyed = true;
        // Detach window-level drag/resize listeners (stopDrag/stopResize are idempotent)
        stopDrag();
        stopResize();
        closeDialogsForWindow(win.id);
        clearPipForWindow(win.id);
        pluginModule?.unmount?.(pluginContainer);
        if (widgetBundle && widgetSurfaceId) widgetBundle.unmountSurface?.(widgetSurfaceId);
        if (builtinInstance) unmountComponent(builtinInstance);
        if (licenseGateInstance) unmountComponent(licenseGateInstance);
        // After plugin teardown: plugins call inspector.close()/clearStatus() there, and early disposal would revive the entry
        clearChromeForWindow(win.id);
    });

    function startDrag(event) {
        // Full-screen titlebar is not draggable; zoom is released by moveWindow
        if (isFullscreen) return;
        focusWindow(win.id);
        dragging = true;
        setGestureActive(true);
        dragOffset = { x: event.clientX - win.x, y: event.clientY - win.y };
        window.addEventListener('pointermove', onDrag);
        window.addEventListener('pointerup', stopDrag, { once: true });
    }

    function onDrag(event) {
        if (!dragging) return;
        moveWindow(win.id, event.clientX - dragOffset.x, event.clientY - dragOffset.y);
    }

    function stopDrag() {
        // Commit once; `wasDragging` keeps the onDestroy call from PUTting
        const wasDragging = dragging;
        dragging = false;
        setGestureActive(false);
        window.removeEventListener('pointermove', onDrag);
        // Explicit removal in case this runs from onDestroy before pointerup
        window.removeEventListener('pointerup', stopDrag);
        if (wasDragging) saveWindowLayout();
    }

    function startResize(event, dir) {
        event.stopPropagation();
        focusWindow(win.id);
        resizing = true;
        setGestureActive(true);
        resizeDir = dir;
        resizeStart = { x: event.clientX, y: event.clientY, width: win.width, height: win.height, left: win.x, top: win.y };
        window.addEventListener('pointermove', onResize);
        window.addEventListener('pointerup', stopResize, { once: true });
    }

    function onResize(event) {
        if (!resizing) return;
        const dx = event.clientX - resizeStart.x;
        const dy = event.clientY - resizeStart.y;

        let width = resizeStart.width;
        let height = resizeStart.height;
        let x = resizeStart.left;
        let y = resizeStart.top;

        if (resizeDir.includes('e')) width = resizeStart.width + dx;
        if (resizeDir.includes('s')) height = resizeStart.height + dy;
        if (resizeDir.includes('w')) {
            width = resizeStart.width - dx;
            x = resizeStart.left + dx;
        }
        if (resizeDir.includes('n')) {
            height = resizeStart.height - dy;
            y = resizeStart.top + dy;
        }

        resizeWindowFromEdge(win.id, resizeDir, { x, y, width, height });
    }

    function stopResize() {
        // Commit once; `wasResizing` keeps the onDestroy call from PUTting
        const wasResizing = resizing;
        resizing = false;
        setGestureActive(false);
        resizeDir = null;
        window.removeEventListener('pointermove', onResize);
        window.removeEventListener('pointerup', stopResize);
        if (wasResizing) saveWindowLayout();
    }
</script>

<div
    bind:this={rootEl}
    class="desktop-window"
    class:is-minimized={hiddenNow}
    class:is-motion-hidden={win.minimized && !hiddenNow}
    class:is-space-inert={spaceInert}
    class:is-fullscreen={isFullscreen}
    style="left:{win.x}px; top:{win.y}px; width:{win.width}px; height:{win.height}px; z-index:{win.zIndex};"
    in:windowOpen={{ origin: openOrigin() }}
    out:windowClose
    on:pointerdown={() => focusWindow(win.id)}
>
    <!-- Spaces slide layer, separate from the open/minimize transform so its duration can differ; transform only when shifted -->
    <div
        class="desktop-window-slide"
        class:is-zoom-enter={$spaceTransition === 'enter'}
        class:is-zoom-exit={$spaceTransition === 'exit'}
        style:--space-shift="{spaceShift}vh"
        style:transform={spaceShift !== 0 ? `translateY(${spaceShift}vh)` : null}
    >
        <WindowChrome
            title={win.title}
            focused={isFocused}
            status={chrome?.status ?? null}
            inspector={chrome?.inspector ?? null}
            inspectorWidth={win.chrome?.inspectorWidth ?? null}
            inspectorCollapsed={win.chrome?.inspectorCollapsed ?? false}
            on:titlepointerdown={(e) => startDrag(e.detail)}
            on:close={() => closeWindow(win.id)}
            on:minimize={() => toggleMinimize(win.id)}
            on:zoom={() => toggleZoom(win.id)}
            on:fullscreen={() => toggleFullscreen(win.id)}
            on:inspectorclose={() => closeInspectorByUser(win.id)}
            on:inspectorcollapse={(e) => setInspectorChrome(win.id, { collapsed: e.detail })}
            on:inspectorresize={(e) => onInspectorResize(e.detail)}
        >
            <div class="desktop-window-body" bind:this={bodyEl}></div>
        </WindowChrome>

        {#if !isFullscreen}
            <div class="resize-edge resize-edge-n" on:pointerdown={(e) => startResize(e, 'n')}></div>
            <div class="resize-edge resize-edge-s" on:pointerdown={(e) => startResize(e, 's')}></div>
            <div class="resize-edge resize-edge-e" on:pointerdown={(e) => startResize(e, 'e')}></div>
            <div class="resize-edge resize-edge-w" on:pointerdown={(e) => startResize(e, 'w')}></div>
            <div class="resize-corner resize-corner-nw" on:pointerdown={(e) => startResize(e, 'nw')}></div>
            <div class="resize-corner resize-corner-ne" on:pointerdown={(e) => startResize(e, 'ne')}></div>
            <div class="resize-corner resize-corner-sw" on:pointerdown={(e) => startResize(e, 'sw')}></div>
            <div class="resize-corner resize-corner-se" on:pointerdown={(e) => startResize(e, 'se')}></div>
        {/if}
    </div>
</div>

<style>
    .desktop-window {
        position: absolute;
        /* Parent layer is pointer-events:none; re-enable so the window captures clicks/drags */
        pointer-events: auto;
    }

    /* Vertical space slide; slower than minimize; transform:none when active keeps the GPU fast-path */
    .desktop-window-slide {
        position: absolute;
        inset: 0;
        transform: none;
        transition: transform 600ms cubic-bezier(0.32, 0.72, 0, 1);
    }

    .desktop-window-slide.is-zoom-enter { transition: transform 0s 350ms; }
    .desktop-window-slide.is-zoom-exit { transition: none; }

    /* Visual frame lives in WindowChrome; this div is geometry/state only */
    .desktop-window.is-motion-hidden {
        pointer-events: none;
    }

    .desktop-window.is-minimized {
        display: none;
    }

    /* Shifted out of the viewport: stays in the DOM but takes no interaction */
    .desktop-window.is-space-inert {
        pointer-events: none;
    }

    /* Full-screen: edge-to-edge and opaque, not glass */
    .desktop-window.is-fullscreen :global(.dlabsos-window),
    .desktop-window.is-fullscreen :global(.dlabsos-window.is-focused) {
        border-radius: 0;
        border: none;
        background: var(--dlabsos-surface-strong);
    }

    /* Plugin/widget mount point, owned by Window (bind:this) so it exists before onMount */
    /* overflow:clip, not hidden: hidden makes a programmatically scrollable container that desyncs from plugin scroll and shows blank content */
    .desktop-window-body {
        flex: 1;
        overflow: clip;
        min-height: 0;
        /* Inspector column is a flex ROW sibling; without this the body won't shrink below its content */
        min-width: 0;
        position: relative;
    }

    /* Light loading indicator until the component mounts (no longer :empty) */
    .desktop-window-body:empty::after {
        content: '';
        position: absolute;
        top: calc(50% - 0.65rem);
        left: calc(50% - 0.65rem);
        width: 1.3rem;
        height: 1.3rem;
        border-radius: 50%;
        border: 2px solid var(--dlabsos-panel-border);
        border-top-color: var(--dlabsos-blue);
        animation: dlabsos-rot 0.8s linear infinite;
        pointer-events: none;
    }

    /* Thin handles on every edge plus corner handles stacked above (higher z-index) so corners win overlaps */
    .resize-edge {
        position: absolute;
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

    /* Corner handles use non-negative offsets so WindowChrome's overflow:hidden does not clip them and hit-areas stay inside the window */
    .resize-corner {
        position: absolute;
        z-index: 2;
        width: 0.9rem;
        height: 0.9rem;
    }

    .resize-corner-nw { top: 0; left: 0; cursor: nwse-resize; }
    .resize-corner-se { bottom: 0; right: 0; cursor: nwse-resize; }
    .resize-corner-ne { top: 0; right: 0; cursor: nesw-resize; }
    .resize-corner-sw { bottom: 0; left: 0; cursor: nesw-resize; }
</style>
