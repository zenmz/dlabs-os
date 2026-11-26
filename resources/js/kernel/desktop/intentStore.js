import { writable } from 'svelte/store';
import { resolveIntent } from '../lib/openIntent.js';
import { openWindow } from './windowStore.js';
import { getManifest, isReady, ready } from './pluginRegistry.js';
import { findWindowSurface, widgetsReady } from './widgetLoader.js';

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
    } else if (installed(target.pluginSlug)) {
        const manifest = (isReady() && getManifest(target.pluginSlug)) || findWindowSurface(target.pluginSlug) || {};
        openWindow({
            pluginSlug: target.pluginSlug,
            args: target.args,
            ...(manifest.width ? { width: manifest.width } : {}),
            ...(manifest.height ? { height: manifest.height } : {}),
            ...(manifest.name || manifest.title ? { title: manifest.name ?? manifest.title } : {}),
        });
    } else {
        return false;
    }

    return true;
}

function installed(slug) {
    return (isReady() && getManifest(slug) !== null) || findWindowSurface(slug) !== null;
}

/** Whether `openIntent(intent)` would open something, after the plugin list has loaded; for hiding links to missing apps. */
export async function canOpenIntent(intent) {
    const target = resolveIntent(intent);
    if (target === null) {
        return false;
    }
    if (target.kind === 'tasks') {
        return true;
    }
    await Promise.all([ready(), widgetsReady()]);

    return installed(target.pluginSlug);
}
