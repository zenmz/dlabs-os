// Core-owned floating PiP: plugins call `ctx.ui.pip.show(component, props)`/`hide()`, wired in kernel/sdk/buildCtx.js via pipFor(); PipHost.svelte renders the chrome.
// Unlike dialogStore.js, PiP is persistent and imperative (the plugin controls when it shows).
import { writable } from 'svelte/store';

export const pips = writable([]); // [{ windowId, component, props }]

/** Created by Window.svelte per plugin window and exposed as `ctx.ui.pip`; one active pip per window (show replaces). */
export function pipFor(windowId) {
    return {
        show(component, props = {}) {
            pips.update((list) => [...list.filter((p) => p.windowId !== windowId), { windowId, component, props }]);
        },
        hide() {
            pips.update((list) => list.filter((p) => p.windowId !== windowId));
        },
    };
}

/** Called by Window.svelte on destroy so the window's PiP goes with it. */
export function clearPipForWindow(windowId) {
    pips.update((list) => list.filter((p) => p.windowId !== windowId));
}
