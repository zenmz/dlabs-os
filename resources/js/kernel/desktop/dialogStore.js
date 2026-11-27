// Core-owned dialogs/modals: plugins call ctx.ui.confirm()/ctx.ui.dialog() and DialogHost.svelte renders each entry.
import { writable } from 'svelte/store';

// Plain writable (not persisted): `resolve`/`component` are JS references and cannot be serialized.
export const dialogs = writable([]);

let seq = 0;

function push(entry) {
    const id = ++seq;
    return new Promise((resolve) => {
        dialogs.update((list) => [...list, { id, resolve, ...entry }]);
    }).finally(() => {
        dialogs.update((list) => list.filter((d) => d.id !== id));
    });
}

/** Created per plugin window by Window.svelte; resolves `true` on confirm, `false` on cancel/backdrop/window close. */
export function confirmFor(windowId) {
    return ({ message, confirmWord = null, confirmLabel = null, dismissible = true }) =>
        push({ windowId, kind: 'confirm', message, confirmWord, confirmLabel, dismissible });
}

/**
 * Created per plugin window by Window.svelte via `ctx.ui.dialog({ title, subtitle, component, props, actions, width, size, wide, chrome, dismissible })`.
 * - `component`: plugin Svelte component (dialog body), required.
 * - `subtitle`: optional muted line rendered under `title` in the standard header.
 * - `actions`: `{ label, variant, onClick(close), submit?, disabled? }[]` rendered in the standard footer.
 * - `chrome`: default `true`; `false` means the component renders its own header/footer.
 * - `dismissible`: default `true`; `false` disables Escape, backdrop close, and header close button.
 * Enter clicks the first `submit: true` action (else the primary/danger one); a body with its own footer should
 * use `type="submit"` and not nest a `<form>`. Resolves with the value passed to `close(value)`.
 */
export function openDialogFor(windowId) {
    return ({ title = null, subtitle = null, component, props = {}, actions = null, width, size = null, wide = false, chrome = true, dismissible = true }) =>
        push({ windowId, kind: 'custom', title, subtitle, component, props, actions, width, size, wide, chrome, dismissible });
}

/** Called by Window.svelte on destroy to drop orphaned dialogs of a closed window. */
export function closeDialogsForWindow(windowId) {
    dialogs.update((list) => {
        list.filter((d) => d.windowId === windowId).forEach((d) => d.resolve(false));
        return list.filter((d) => d.windowId !== windowId);
    });
}
