// Core-owned window chrome: FOOTER (status bar) + INSPECTOR (right panel), rendered as flex children by WindowChrome.svelte.
// Transient state lives here; persistent geometry (inspector width, collapsed) lives in windowStore.js.
import { get, writable } from 'svelte/store';
import { setInspectorChrome, onWindowArgs, clearWindowArgListeners, closeWindow, setWindowArgs, setWindowTitle } from './windowStore.js';

// [{ windowId, status, inspector }]
//   status    = null | { state, left: item[], right: item[] }
//   inspector = null | { title, el, onClose }
export const windowChromes = writable([]);

/** Chrome entry of one window (null if the plugin never used it). */
function entry(windowId) {
    return get(windowChromes).find((c) => c.windowId === windowId) ?? null;
}

/** `create: false` for removing operations so teardown never resurrects an entry cleared by `clearChromeForWindow`. */
function patch(windowId, changes, { create = true } = {}) {
    windowChromes.update((list) => {
        const found = list.find((c) => c.windowId === windowId);
        if (!found) return create ? [...list, { windowId, status: null, inspector: null, ...changes }] : list;
        return list.map((c) => (c.windowId === windowId ? { ...c, ...changes } : c));
    });
}

// Items may be plain strings; normalized in one place.
function normalizeItems(items) {
    if (!items) return [];
    return (Array.isArray(items) ? items : [items])
        .map((it) => (typeof it === 'string' ? { text: it } : it))
        // Plugin guards like `n && {…}` yield 0 and '', not false; empty items would still render a <span> that eats footer gap.
        .filter((it) => it && (it.text || it.icon || it.spinner));
}

/** Created per window by Window.svelte (`chromeFor(win.id)`) and exposed to plugins as `ctx.window`. */
export function chromeFor(windowId) {
    return {
        /** Replaces the whole footer content: `{ state, left: item[], right: item[] }`; item = `{ text, tone?, icon?, title?, onClick?, spinner? }`, `icon` by registry name. */
        setStatus(status) {
            if (!status) return this.clearStatus();
            patch(windowId, {
                status: {
                    state: status.state ?? 'idle',
                    left: normalizeItems(status.left),
                    right: normalizeItems(status.right),
                },
            });
        },

        /** Removes the footer entirely (not an empty bar). */
        clearStatus() {
            patch(windowId, { status: null }, { create: false });
        },

        inspector: {
            /** Opens the right panel and returns a detached DOM element for the plugin to mount into; a repeat call returns the cleared container (plugin must unmount its old instance first). */
            open({ title = '', width } = {}) {
                const current = entry(windowId)?.inspector ?? null;
                const el = current?.el ?? document.createElement('div');
                // a definite height lets a plugin pin a footer (chat input) with height:100%; taller content still scrolls in the inspector body
                el.style.height = '100%';
                el.replaceChildren();
                if (!current) {
                // New panel: collapsed is a per-panel user decision, not a lasting preference.
                    setInspectorChrome(windowId, { collapsed: false });
                // `width` is only the initial width, used when the window has no stored width.
                    if (width) setInspectorChrome(windowId, { width }, { onlyIfUnset: true });
                }
                patch(windowId, { inspector: { title, el, onClose: current?.onClose ?? null } });
                return el;
            },

            /** Replaces the panel header title without rebuilding its content. */
            setTitle(title) {
                const current = entry(windowId)?.inspector;
                if (current) patch(windowId, { inspector: { ...current, title } });
            },

            /** Closes the panel; does NOT trigger onClose. */
            close() {
                patch(windowId, { inspector: null }, { create: false });
            },

            /** Called when the USER closes the panel via the header X; not triggered by programmatic close() to avoid loops. */
            onClose(fn) {
                const current = entry(windowId)?.inspector;
                if (current) patch(windowId, { inspector: { ...current, onClose: fn } });
            },

            get isOpen() {
                return !!entry(windowId)?.inspector;
            },
        },

        /** Args from another `openWindow` call on this already-open window; returns an unsubscribe. */
        onArgs(callback) {
            return onWindowArgs(windowId, callback);
        },

        /** Replaces this window's persisted args without focus or `onArgs`; for dropping one-shot requests after handling. */
        setArgs(args) {
            return setWindowArgs(windowId, args);
        },

        /** Replaces this window's title (window aria-label & taskbar, persisted). */
        setTitle(title) {
            return setWindowTitle(windowId, title);
        },

        /** Closes this window, like the close button. */
        close() {
            closeWindow(windowId);
        },
    };
}

/** Called by WindowChrome when the user presses X in the inspector header. */
export function closeInspectorByUser(windowId) {
    const current = entry(windowId)?.inspector;
    patch(windowId, { inspector: null });
    current?.onClose?.();
}

/** Called by Window.svelte in onDestroy; closing a window drops its chrome. */
export function clearChromeForWindow(windowId) {
    windowChromes.update((list) => list.filter((c) => c.windowId !== windowId));
    clearWindowArgListeners(windowId);
}
