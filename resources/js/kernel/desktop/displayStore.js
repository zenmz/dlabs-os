// Layar penuh browser untuk SELURUH desktop (Fullscreen API) — beda dari
// toggleZoom/toggleFullscreen di windowStore.js yang cuma mengatur geometri satu
// window di dalam viewport. Sengaja tidak dipersist: browser menolak masuk
// fullscreen tanpa gestur user, jadi state tersimpan pasti berbohong saat boot.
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

// Esc yang dipakai browser utk keluar fullscreen tak boleh ikut menutup space —
// keydown bisa tiba sesudah fullscreenchange, jadi state saja tak cukup.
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
    // Target wajib documentElement: tooltip/context menu/dialog/toast mem-portal
    // ke document.body, jadi fullscreen pada elemen turunan membuatnya hilang.
    const el = doc.documentElement;
    const request = el.requestFullscreen?.bind(el) || el.webkitRequestFullscreen?.bind(el);
    if (!request) return;
    try {
        await request({ navigationUI: 'hide' });
    } catch {
        toast({ message: 'Browser menolak masuk layar penuh.', variant: 'warn' });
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
