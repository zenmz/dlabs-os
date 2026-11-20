import { writable } from 'svelte/store';
import { resolveIntent } from '../lib/openIntent.js';
import { openWindow } from './windowStore.js';
import { getManifest } from './pluginRegistry.js';
import { findWindowSurface } from './widgetLoader.js';

/** `{taskId, at}` while the task dialog is asked to open; Desktop owns the dialog and clears it on close. */
export const taskDialogRequest = writable(null);

/** Opens an `open_intent {slug, args}`; false when the intent is malformed or names no installed target. */
export function openIntent(intent) {
    const target = resolveIntent(intent);
    if (target === null) {
        return false;
    }
    if (target.kind === 'tasks') {
        taskDialogRequest.set({ taskId: target.taskId, at: Date.now() });
    } else if (getManifest(target.pluginSlug) || findWindowSurface(target.pluginSlug)) {
        openWindow({ pluginSlug: target.pluginSlug, args: target.args });
    } else {
        return false;
    }

    return true;
}
