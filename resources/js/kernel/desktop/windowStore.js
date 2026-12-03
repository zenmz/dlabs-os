import { derived, get, writable } from 'svelte/store';
import { isAppFocused, isWindowFocused } from './windowFocus.js';
import { swallow, warn } from '../lib/log.js';
import { cloneWindowArgs, createWindowArgsChannel, restoredWindowArgs } from '../lib/windowArgs.js';
import { createSerialSaver } from '../lib/serialSave.js';
import { cleanWindowTitle } from '../lib/windowTitle.js';
// Side-effect import: initialises window.Echo for realtime sync.
import '../../echo.js';
import { PENDING_DISPLAY, PRIMARY_DISPLAY, belongsToDisplay, currentDisplay } from './displayModeStore.js';
import { VIEWPORT_MARGIN, centerWindows, clampInside as clampInsideAt, clampPosition as clampPositionAt } from './windowGeometry.js';

const STORAGE_KEY = 'workspace.windows.v1';
const STORAGE_SPACE_KEY = 'workspace.activeSpace.v1';
const API_URL = '/api/window-layout';
const MIN_WIDTH = 260;
const MIN_HEIGHT = 180;
const ZOOM_GAP = 8;

// crypto.randomUUID is missing on insecure origins (custom hostname over http); getRandomValues still works.
function randomId() {
    if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
        return crypto.randomUUID();
    }
    const bytes = new Uint8Array(16);
    crypto.getRandomValues(bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    const hex = [...bytes].map((b) => b.toString(16).padStart(2, '0')).join('');
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

function viewportSize() {
    if (typeof window === 'undefined') return { w: 1280, h: 800 };
    return { w: window.innerWidth, h: window.innerHeight };
}

function clampInside(win) {
    const { w, h } = viewportSize();
    return clampInsideAt(win, w, h);
}

function clampPosition(win) {
    const { w, h } = viewportSize();
    return clampPositionAt(win, w, h);
}

// req* keep the size the user asked for so viewport clamping is not lossy when the browser widens again.
function fitToViewport(win, clamp = clampPosition) {
    // Zoomed/full-screen windows re-fill the viewport instead of just clamping.
    if (win.mode === 'fullscreen') {
        const r = fullscreenRect();
        return { ...win, ...r, reqWidth: r.width, reqHeight: r.height };
    }
    if (win.mode === 'zoom') {
        const r = zoomRect();
        return { ...win, ...r, reqWidth: r.width, reqHeight: r.height };
    }
    const { w: vw, h: vh } = viewportSize();
    const maxW = Math.max(MIN_WIDTH, vw - VIEWPORT_MARGIN * 2);
    const maxH = Math.max(MIN_HEIGHT, vh - VIEWPORT_MARGIN * 2);
    const reqWidth = win.reqWidth ?? win.width;
    const reqHeight = win.reqHeight ?? win.height;
    const width = Math.min(reqWidth, maxW);
    const height = Math.min(reqHeight, maxH);
    return clamp({ ...win, reqWidth, reqHeight, width, height });
}

// Fallback offset applies when the dock is not in the DOM yet.
function zoomRect() {
    const { w: vw, h: vh } = viewportSize();
    const dock = typeof document !== 'undefined' ? document.querySelector('.desktop-dock') : null;
    const x = dock ? Math.round(dock.getBoundingClientRect().right + ZOOM_GAP) : 88;
    return {
        x,
        y: 0,
        width: Math.max(MIN_WIDTH, vw - x),
        height: Math.max(MIN_HEIGHT, vh),
    };
}

function fullscreenRect() {
    const { w: vw, h: vh } = viewportSize();
    return { x: 0, y: 0, width: vw, height: vh };
}

// In extend mode each desktop keeps its own anti-flash cache, so a tab never boots showing another desktop's windows.
function cacheKey(base, display = get(currentDisplay)) {
    return display ? `${base}:${display}` : base;
}

function loadPersisted() {
    if (get(currentDisplay) === PENDING_DISPLAY) return [];
    try {
        const raw = localStorage.getItem(cacheKey(STORAGE_KEY));
        return raw ? JSON.parse(raw) : [];
    } catch (e) {
        warn('windowStore', 'corrupt window localStorage cache, discarded', e);
        return [];
    }
}

function loadPersistedSpaceId() {
    try {
        const raw = localStorage.getItem(cacheKey(STORAGE_SPACE_KEY));
        return raw ? JSON.parse(raw) : null;
    } catch (e) {
        warn('windowStore', 'corrupt active-space localStorage cache, discarded', e);
        return null;
    }
}

// Drop a stored space that no longer points at an existing full-screen window.
function validSpaceId(list, id) {
    const w = id ? list.find((x) => x.id === id) : null;
    return w && w.mode === 'fullscreen' ? w.id : null;
}

// Per-window (not per-plugin) chrome geometry, so two windows of one plugin can differ.
const INSPECTOR_MIN = 240;
const INSPECTOR_MAX = 640;
// null = never proposed nor dragged; a plugin proposal must not overwrite a user-dragged width.
function normalizeChrome(chrome) {
    return {
        // Round: pointer drags yield fractional pixels that would be persisted.
        inspectorWidth: Number.isFinite(chrome?.inspectorWidth)
            ? Math.round(Math.min(INSPECTOR_MAX, Math.max(INSPECTOR_MIN, chrome.inspectorWidth)))
            : null,
        inspectorCollapsed: !!chrome?.inspectorCollapsed,
    };
}

// Re-clamp on load: the layout may come from a larger screen.
function loadCachedWindows() {
    return loadPersisted().map((w) => fitToViewport(w)).map((w) => ({
        ...w,
        parentWindowId: w.parentWindowId ?? null,
        args: restoredWindowArgs(w.args),
        chrome: normalizeChrome(w.chrome),
    }));
}

const initial = loadCachedWindows();

let nextZ = 0;

function recomputeCounters(list) {
    nextZ = 1 + list.reduce((max, w) => Math.max(max, w.zIndex), 0);
}

recomputeCounters(initial);

export const windows = writable(initial);

// Active full-screen space; null = regular desktop. Seeded from localStorage (anti-flash), overridden by the server.
export const activeSpaceId = writable(validSpaceId(initial, loadPersistedSpaceId()));
// macOS-style: entering/leaving full-screen zooms the window over a still desktop instead of sliding spaces
export const spaceTransition = writable('slide');
let spaceTransitionTimer = null;
function setSpaceTransition(kind) {
    clearTimeout(spaceTransitionTimer);
    spaceTransition.set(kind);
    spaceTransitionTimer = setTimeout(() => spaceTransition.set('slide'), 450);
}

windows.subscribe((list) => {
    if (get(currentDisplay) === PENDING_DISPLAY) return;
    try {
        localStorage.setItem(cacheKey(STORAGE_KEY), JSON.stringify(list));
    } catch {
        // localStorage unavailable (private mode) — layout just won't persist.
    }
});

activeSpaceId.subscribe((id) => {
    if (get(currentDisplay) === PENDING_DISPLAY) return;
    try {
        localStorage.setItem(cacheKey(STORAGE_SPACE_KEY), JSON.stringify(id ?? null));
    } catch {
        // localStorage unavailable — ignore.
    }
});

// The active full-screen space of this tab's desktop; `activeSpace` alone is the primary desktop's (layouts saved before displays existed).
function activeSpaceFor(data, display) {
    if (display === null) return data.activeSpace ?? null;
    if (data.activeSpaces && typeof data.activeSpaces === 'object') return data.activeSpaces[display] ?? null;

    return display === PRIMARY_DISPLAY ? data.activeSpace ?? null : null;
}

export function applyServerState(data) {
    if (!Array.isArray(data.windows)) return;
    const display = get(currentDisplay);
    if (display === PENDING_DISPLAY) return;
    // Soft migration: layouts saved before windowUid existed get an id once, and `healed` writes it back so tabs don't diverge.
    let healed = false;
    const hydrated = data.windows.filter((w) => belongsToDisplay(w, display)).map((w) => fitToViewport({
        id: w.windowUid ?? (() => { healed = true; return randomId(); })(),
        pluginSlug: w.pluginSlug,
        title: w.title ?? '',
        instanceKey: w.instanceKey ?? null,
        parentWindowId: w.parentWindowId ?? null,
        args: restoredWindowArgs(w.args),
        x: w.x,
        y: w.y,
        width: w.width,
        height: w.height,
        zIndex: w.zIndex,
        minimized: !!w.minimized,
        mode: w.mode ?? 'normal',
        restore: w.restore ?? null,
        chrome: normalizeChrome(w.chrome),
        display: w.display ?? null,
    }));
    recomputeCounters(hydrated);
    windows.set(hydrated);
    activeSpaceId.set(validSpaceId(hydrated, activeSpaceFor(data, display)));
    if (healed) saveWindowLayout();
}

// Sent as originId on every PUT so this tab can ignore its own broadcast echo.
export const clientId = randomId();

// Incoming broadcasts are deferred during drag/resize so an in-progress gesture isn't snapped back; the commit re-triggers sync.
let gestureActive = false;
export function setGestureActive(active) {
    gestureActive = active;
}

// The server is the final source of truth; localStorage is only an anti-flash cache.
function loadServerState() {
    return fetch(API_URL)
        .then((r) => r.json())
        .then((data) => applyServerState(data))
        .catch(swallow('windowStore', 'failed to load window-layout — using localStorage cache'));
}

loadServerState();

// Switching mirror/extend or settling which desktop this tab is swaps the whole window set, so reload it for the new desktop.
let lastDisplay = get(currentDisplay);
currentDisplay.subscribe((display) => {
    if (display === lastDisplay) return;
    lastDisplay = display;
    if (display === PENDING_DISPLAY) {
        windows.set([]);
        activeSpaceId.set(null);
        return;
    }
    const cached = loadCachedWindows();
    recomputeCounters(cached);
    windows.set(cached);
    activeSpaceId.set(validSpaceId(cached, loadPersistedSpaceId()));
    loadServerState();
});

// Public channel on purpose (single-user, no auth); the sender ignores its own echo via originId.
if (typeof window !== 'undefined' && typeof window.Echo !== 'undefined') {
    window.Echo.channel('window-layout').listen('.window-layout.updated', (data) => {
        if (data.originId && data.originId === clientId) return;
        if (gestureActive) return;
        applyServerState(data);
    });
}

// Called at commit points only, never per pixel in moveWindow/resizeWindow.

export function buildWindowLayoutPayload() {
    return {
        windows: get(windows).map((w) => ({
            windowUid: w.id,
            pluginSlug: w.pluginSlug,
            instanceKey: w.instanceKey,
            parentWindowId: w.parentWindowId ?? null,
            title: w.title,
            x: w.x,
            y: w.y,
            width: w.width,
            height: w.height,
            zIndex: w.zIndex,
            minimized: w.minimized,
            args: w.args,
            mode: w.mode ?? 'normal',
            restore: w.restore ?? null,
            chrome: w.chrome ?? null,
            display: w.display ?? null,
        })),
        // Active space windowUid (null = desktop), so reload restores the same full-screen view.
        activeSpace: get(activeSpaceId),
        // Extend mode: the server replaces only this desktop's windows and keeps the other tabs'.
        display: get(currentDisplay),
        viewport: (({ w, h }) => ({ width: w, height: h }))(viewportSize()),
        originId: clientId,
    };
}

export const saveWindowLayout = createSerialSaver(async () => {
    // A tab still settling its desktop holds no windows of its own, so it has nothing to commit.
    if (get(currentDisplay) === PENDING_DISPLAY) return;
    try {
        await fetch(API_URL, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify(buildWindowLayoutPayload()),
        });
    } catch (e) {
        // Save failed — local state stays in use, just not persisted to the server.
        warn('windowStore', 'failed to save window-layout', e);
    }
});

// keepalive lets the final flush survive page unload, which a plain fetch does not.
if (typeof window !== 'undefined') {
    window.addEventListener('beforeunload', () => {
        if (get(currentDisplay) === PENDING_DISPLAY) return;
        try {
            fetch(API_URL, {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
                body: JSON.stringify(buildWindowLayoutPayload()),
                keepalive: true,
            });
        } catch (e) {
            // Best effort only.
            warn('windowStore', 'beforeunload window-layout flush failed', e);
        }
    });
}

const windowArgs = createWindowArgsChannel();

/** Subscribes to new args for a live window `id` (used by `ctx.window.onArgs`); returns the unsubscribe. */
export function onWindowArgs(id, callback) {
    return windowArgs.subscribe(id, callback);
}

export function clearWindowArgListeners(id) {
    windowArgs.clear(id);
}

/** Replaces window `id` args without focusing or calling `onArgs`; `false` (no layout save) if the window is missing or `cloneWindowArgs` rejects the args. */
export function setWindowArgs(id, rawArgs) {
    if (!get(windows).some((w) => w.id === id)) return false;
    const args = cloneWindowArgs(rawArgs);
    if (args === undefined) return false;
    windows.update((list) => list.map((w) => (w.id === id ? { ...w, args } : w)));
    saveWindowLayout();
    return true;
}

/** Renames window `id` (chrome and taskbar, persisted); `false` if the window is missing or `cleanWindowTitle` rejects the title. */
export function setWindowTitle(id, rawTitle) {
    const title = cleanWindowTitle(rawTitle);
    const current = get(windows).find((w) => w.id === id);
    if (!current || title === null) return false;
    if (current.title === title) return true;
    windows.update((list) => list.map((w) => (w.id === id ? { ...w, title } : w)));
    saveWindowLayout();
    return true;
}

export function openWindow({ pluginSlug, title, width = 480, height = 360, args: rawArgs, instanceKey, parentWindowId = null }) {
    const args = cloneWindowArgs(rawArgs);
    // Dedup: one window per plugin/widget by default; `instanceKey` allows several windows with different context. A live window receives new args via ctx.window.onArgs (replaced, not merged).
    const existing = get(windows).find(
        (w) => w.pluginSlug === pluginSlug && (w.instanceKey ?? null) === (instanceKey ?? null),
    );
    if (existing) {
        // `undefined` = caller passed no args (dock click); `null` is a valid "clear".
        if (args !== undefined) {
            windows.update((list) => list.map((w) => (w.id === existing.id ? { ...w, args } : w)));
        }
        restoreWindow(existing.id);
        if (args !== undefined) windowArgs.deliver(existing.id, args);
        return existing.id;
    }

    const parent = parentWindowId ? get(windows).find((w) => w.id === parentWindowId) : null;
    if (parent && parent.mode === 'fullscreen') {
        // Stay in the parent space so the child shows above the full-screen app.
        activeSpaceId.set(parent.id);
    } else {
        // New windows are always normal; leave any full-screen space so it is visible.
        activeSpaceId.set(null);
    }

    // Stable UUID for the window's lifetime, never reassigned (keyed each would reuse the wrong instance otherwise).
    const id = randomId();
    const z = nextZ++;
    windows.update((list) => {
        let fitted;
        if (parent) {
            const initialX = Math.round(parent.x + (parent.width - width) / 2);
            const initialY = Math.round(parent.y + (parent.height - height) / 2);
            fitted = fitToViewport({ x: initialX, y: initialY, width, height }, clampInside);
        } else {
            const cascade = (list.length % 6) * 24;
            // The manifest size may exceed the screen; fitToViewport decides the final size.
            fitted = fitToViewport({ x: 80 + cascade, y: 60 + cascade, width, height }, clampInside);
        }
        return [
            ...list,
            {
                id,
                pluginSlug,
                title,
                instanceKey: instanceKey ?? null,
                parentWindowId: parent ? parent.id : null,
                args: args ?? null,
                ...fitted,
                zIndex: z,
                minimized: false,
                mode: 'normal',
                restore: null,
                chrome: normalizeChrome(null),
                display: get(currentDisplay),
            },
        ];
    });
    saveWindowLayout();
    return id;
}

/** Changes window chrome geometry (inspector width/fold).
 * `opts.onlyIfUnset` makes a plugin width a proposal that never overwrites a user-dragged width.
 * `opts.commit` writes to the server now; skipped during pointermove, committed once on pointerup. */
export function setInspectorChrome(id, changes, opts = {}) {
    let changed = false;
    windows.update((list) => list.map((w) => {
        if (w.id !== id) return w;
        const chrome = normalizeChrome(w.chrome);
        if (opts.onlyIfUnset && chrome.inspectorWidth !== null) return w;
        // `in`, not `??`: `width: null` is a valid "reset to default width".
        const next = normalizeChrome({
            inspectorWidth: 'width' in changes ? changes.width : chrome.inspectorWidth,
            inspectorCollapsed: 'collapsed' in changes ? changes.collapsed : chrome.inspectorCollapsed,
        });
        if (next.inspectorWidth === chrome.inspectorWidth && next.inspectorCollapsed === chrome.inspectorCollapsed) return w;
        changed = true;
        return { ...w, chrome: next };
    }));
    // A gesture commit must save even if this call changed nothing: the final value was already written by the last pointermove.
    if (opts.commit === true || (changed && opts.commit !== false)) saveWindowLayout();
}

export function closeWindow(id) {
    const list = get(windows);
    const targetWin = list.find((w) => w.id === id);
    const parentId = targetWin?.parentWindowId ?? null;
    const parent = parentId ? list.find((w) => w.id === parentId) : null;

    // If the closed window was the active space: go to its fullscreen parent's space, else the desktop.
    if (get(activeSpaceId) === id) {
        if (parent && parent.mode === 'fullscreen') {
            activeSpaceId.set(parent.id);
        } else {
            activeSpaceId.set(null);
        }
    }

    windows.update((l) => l.filter((w) => w.id !== id));
    windowArgs.clear(id);
    saveWindowLayout();

    // Refocus the parent if present and not minimized
    if (parentId && parent && !parent.minimized) {
        focusWindow(parentId);
        if (parent.mode === 'fullscreen') {
            activeSpaceId.set(parent.id);
        }
    }
}

export function focusWindow(id) {
    const z = nextZ++;
    windows.update((list) => {
        const target = list.find((w) => w.id === id);
        if (!target) return list;
        const children = list.filter((w) => w.parentWindowId === id && !w.minimized);
        let currentZ = z;
        return list.map((w) => {
            if (w.id === id) return { ...w, zIndex: currentZ };
            const isChild = children.some((c) => c.id === w.id);
            if (isChild) return { ...w, zIndex: ++currentZ };
            return w;
        });
    });
    saveWindowLayout();
}

/** Reactive: whether window `id` is focused inside the desktop (topmost non-minimized). Matches `topZIndex`/`is-active` in Desktop.svelte; does not reflect OS/tab focus. */
export function windowFocused(id) {
    return derived([windows, activeSpaceId], ([$list, $space]) => isWindowFocused($list, $space, id));
}

// Dock click on an app that is already in front minimizes it (taskbar behaviour); otherwise the caller opens/raises it.
export function appIsFocused(pluginSlug) {
    return isAppFocused(get(windows), get(activeSpaceId), pluginSlug);
}

export function moveWindow(id, x, y) {
    // Manual drag makes the window "normal" at that rect (leaves zoom).
    windows.update((list) => list.map((w) => (w.id === id ? clampPosition({ ...w, x, y, mode: 'normal', restore: null }) : w)));
}

export function resizeWindow(id, width, height) {
    windows.update((list) =>
        list.map((w) =>
            w.id === id
                ? fitToViewport({ ...w, reqWidth: Math.max(MIN_WIDTH, width), reqHeight: Math.max(MIN_HEIGHT, height) })
                : w,
        ),
    );
}

// Resize from any edge/corner (dir combines n/s/e/w); left/top edges shift x/y so the opposite edge stays put.
export function resizeWindowFromEdge(id, dir, rect) {
    windows.update((list) =>
        list.map((w) => {
            if (w.id !== id) return w;
            let { x, y, width, height } = rect;
            // Only the top edge is bounded (titlebar can't pass the screen top), anchored by the bottom edge.
            if (y < 0) { height += y; y = 0; }

            // Minimum size reached — shift the anchor according to the dragged side.
            if (width < MIN_WIDTH) {
                if (dir.includes('w')) x -= MIN_WIDTH - width;
                width = MIN_WIDTH;
            }
            if (height < MIN_HEIGHT) {
                if (dir.includes('n')) y -= MIN_HEIGHT - height;
                height = MIN_HEIGHT;
            }
            // Manual resize records the requested size and leaves zoom.
            return clampPosition({ ...w, x, y, width, height, reqWidth: width, reqHeight: height, mode: 'normal', restore: null });
        }),
    );
}

function snapshotRect(w) {
    return { x: w.x, y: w.y, width: w.width, height: w.height };
}

// Double-click titlebar: fill the desktop area (dock stays visible); a floating window, not a Space.
export function toggleZoom(id) {
    windows.update((list) =>
        list.map((w) => {
            if (w.id !== id) return w;
            if (w.mode === 'zoom') {
                const r = w.restore ?? snapshotRect(w);
                return fitToViewport({ ...w, mode: 'normal', restore: null, reqWidth: r.width, reqHeight: r.height, ...r });
            }
            // From normal save restore; from fullscreen keep the old restore.
            const restore = w.mode === 'normal' ? snapshotRect(w) : w.restore;
            const r = zoomRect();
            return { ...w, mode: 'zoom', restore, ...r, reqWidth: r.width, reqHeight: r.height };
        }),
    );
    // Zoom is not part of Spaces — return to the regular desktop.
    if (get(activeSpaceId) === id) activeSpaceId.set(null);
    focusWindow(id);
    saveWindowLayout();
}

// Green button: edge-to-edge full-screen and enter the Spaces system.
export function toggleFullscreen(id) {
    let willEnter = false;
    windows.update((list) =>
        list.map((w) => {
            if (w.id !== id) return w;
            if (w.mode === 'fullscreen') {
                const r = w.restore ?? snapshotRect(w);
                return fitToViewport({ ...w, mode: 'normal', restore: null, reqWidth: r.width, reqHeight: r.height, ...r });
            }
            willEnter = true;
            const restore = w.mode === 'normal' ? snapshotRect(w) : w.restore;
            const r = fullscreenRect();
            return { ...w, mode: 'fullscreen', restore, ...r, reqWidth: r.width, reqHeight: r.height };
        }),
    );
    // Entering full-screen shows its space; leaving returns to the desktop.
    setSpaceTransition(willEnter ? 'enter' : 'exit');
    activeSpaceId.set(willEnter ? id : null);
    if (willEnter) focusWindow(id);
    saveWindowLayout();
}

function spaceSequence() {
    const fs = get(windows)
        .filter((w) => w.mode === 'fullscreen' && !w.minimized)
        .map((w) => w.id);
    return [null, ...fs];
}

export function goToSpace(dir) {
    const seq = spaceSequence();
    if (seq.length <= 1) return; // nothing to switch to
    const cur = get(activeSpaceId);
    let idx = seq.indexOf(cur);
    if (idx === -1) idx = 0; // active space gone (e.g. closed) — start from desktop
    const next = Math.min(seq.length - 1, Math.max(0, idx + dir));
    const target = seq[next];
    activeSpaceId.set(target);
    if (target != null) focusWindow(target); // focusWindow also saves layout
    else saveWindowLayout(); // back to desktop — still persist active space = null
}

// Leave the space and return to the desktop (Esc).
export function exitSpace() {
    if (get(activeSpaceId) == null) return;
    activeSpaceId.set(null);
    saveWindowLayout();
}

export function toggleMinimize(id) {
    // Minimizing the active full-screen window returns to the desktop (else activeSpaceId sticks to a hidden window).
    if (get(activeSpaceId) === id) activeSpaceId.set(null);
    windows.update((list) => list.map((w) => (w.id === id ? { ...w, minimized: !w.minimized } : w)));
    saveWindowLayout();
}

export function restoreWindow(id) {
    focusWindow(id);
    windows.update((list) => list.map((w) => (w.id === id ? { ...w, minimized: false } : w)));
    // Restoring a full-screen window shows its space again.
    const w = get(windows).find((x) => x.id === id);
    if (w?.mode === 'fullscreen') activeSpaceId.set(id);
    saveWindowLayout();
}

export function getWindowsForApp(pluginSlug) {
    return get(windows).filter((w) => w.pluginSlug === pluginSlug);
}

export function focusAllWindowsForApp(pluginSlug) {
    getWindowsForApp(pluginSlug).forEach((w) => restoreWindow(w.id));
}

export function hideAllWindowsForApp(pluginSlug) {
    getWindowsForApp(pluginSlug).forEach((w) => {
        if (!w.minimized) toggleMinimize(w.id);
    });
}

export function closeAllWindowsForApp(pluginSlug) {
    getWindowsForApp(pluginSlug).forEach((w) => closeWindow(w.id));
}

// Keep windows fully reachable when the browser shrinks; debounced via rAF.
export function clampWindowsToViewport() {
    windows.update((list) => list.map((w) => fitToViewport(w)));
}

export function centerAllWindows() {
    const { w: vw, h: vh } = viewportSize();
    const left = Math.max(0, zoomRect().x);
    windows.update((list) => centerWindows(list, vw, vh, left));
    saveWindowLayout();
}

if (typeof window !== 'undefined') {
    let raf = 0;
    window.addEventListener('resize', () => {
        cancelAnimationFrame(raf);
        raf = requestAnimationFrame(clampWindowsToViewport);
    });
}
