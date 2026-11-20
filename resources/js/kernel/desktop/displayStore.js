// Browser fullscreen for the WHOLE desktop (Fullscreen API), unlike windowStore's per-window zoom.
// Not persisted: browsers refuse fullscreen without a user gesture, so stored state would lie at boot.
import { writable } from 'svelte/store';
import { toast } from './toastStore.js';
import { tSync } from '../lib/i18n/index.js';

const doc = typeof document === 'undefined' ? null : document;

export const displayFullscreenSupported = Boolean(
    doc && (doc.fullscreenEnabled || doc.webkitFullscreenEnabled)
);

export const displayFullscreen = writable(false);

function currentElement() {
    return doc ? (doc.fullscreenElement || doc.webkitFullscreenElement || null) : null;
}

let exitedAt = 0;
let wasActive = false;

function sync() {
    const active = Boolean(currentElement());
    if (wasActive && !active) exitedAt = Date.now();
    wasActive = active;
    displayFullscreen.set(active);
}

// Esc used by the browser to exit fullscreen must not also close a space; keydown can arrive after fullscreenchange
export function escapeBelongsToFullscreen() {
    return Boolean(currentElement()) || Date.now() - exitedAt < 300;
}

if (doc) {
    doc.addEventListener('fullscreenchange', sync);
    doc.addEventListener('webkitfullscreenchange', sync);
    sync();
}

export async function enterDisplayFullscreen() {
    if (!doc || currentElement()) return;
    // Target must be documentElement: tooltips/menus/dialogs portal to body and would vanish otherwise
    const el = doc.documentElement;
    const request = el.requestFullscreen?.bind(el) || el.webkitRequestFullscreen?.bind(el);
    if (!request) return;
    try {
        await request({ navigationUI: 'hide' });
    } catch {
        toast({ message: tSync('desktop.fullscreenDenied'), variant: 'warn' });
    }
}

export async function exitDisplayFullscreen() {
    if (!doc || !currentElement()) return;
    const exit = doc.exitFullscreen?.bind(doc) || doc.webkitExitFullscreen?.bind(doc);
    if (!exit) return;
    try {
        await exit();
    } catch {
        toast({ message: tSync('desktop.exitFullscreenFailed'), variant: 'warn' });
    }
}

export function toggleDisplayFullscreen() {
    return currentElement() ? exitDisplayFullscreen() : enterDisplayFullscreen();
}
