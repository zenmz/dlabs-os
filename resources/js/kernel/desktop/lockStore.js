import { writable } from 'svelte/store';
import { swallow, warn } from '../lib/log.js';

// Screen lock (PIN) — a macOS-style UX lock, not auth (see LockService.php). Initial state comes from
// window.__DLABS_BOOT__ so Desktop.svelte's render gate knows the lock state before any fetch (no desktop flash).

const boot = (typeof window !== 'undefined' && window.__DLABS_BOOT__) || {};

export const pinEnabled = writable(!!boot.lockEnabled);
export const idleMinutes = writable(Number(boot.idleMinutes) || 0);
export const pinLength = writable(Number(boot.pinLength) || 6);
export const displayName = writable(boot.displayName || '');

// Starts LOCKED on every fresh page load when a PIN is active; unlock only via a correct PIN.
export const locked = writable(!!boot.lockEnabled);

export function lock() {
    locked.set(true);
}

export function unlock() {
    locked.set(false);
}

// Fire-and-forget: report every `locked` change to the server — the only "user at the desktop" signal for the HUMAN→AI proxy (see P2pService::isAway()).
if (typeof window !== 'undefined') {
    locked.subscribe((v) => {
        fetch('/api/lock/presence', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ state: v ? 'locked' : 'unlocked' }),
        }).catch(swallow('lockStore', 'failed to send lock presence signal'));
    });
}

// Verify the PIN against the backend (endpoint throttled 5/min). Returns { ok, throttled, offline }:
// throttled = HTTP 429; offline = the server's answer cannot be trusted (network error, non-2xx other than 429,
// non-JSON body), distinct from a plain `ok:false` (wrong PIN) so a reloading server never shows a CORRECT PIN as wrong.
export async function verifyPin(pin) {
    let res;
    try {
        res = await fetch('/api/lock/verify', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ pin }),
        });
    } catch (e) {
        warn('lockStore', 'failed to reach the server during PIN verification', e);
        return { ok: false, throttled: false, offline: true };
    }

    if (res.status === 429) return { ok: false, throttled: true, offline: false };

    if (!res.ok) {
        warn('lockStore', `PIN verification failed — server replied ${res.status}`);
        return { ok: false, throttled: false, offline: true };
    }

    const data = await res.json().catch((e) => {
        warn('lockStore', 'PIN verification reply is not valid JSON', e);
        return null;
    });
    if (!data) return { ok: false, throttled: false, offline: true };

    return { ok: !!data.ok, throttled: false, offline: false };
}

// --- Idle auto-lock ---
// Locks after `idleMinutes` without activity (skipped when 0/off or no PIN); the timer is not armed while locked.
if (typeof window !== 'undefined') {
    let enabled = !!boot.lockEnabled;
    let idleMs = (Number(boot.idleMinutes) || 0) * 60000;
    let isLocked = !!boot.lockEnabled;
    let timer = null;

    const arm = () => {
        if (timer) clearTimeout(timer);
        timer = null;
        if (!enabled || isLocked || idleMs <= 0) return;
        timer = setTimeout(() => locked.set(true), idleMs);
    };

    pinEnabled.subscribe((v) => { enabled = v; arm(); });
    idleMinutes.subscribe((v) => { idleMs = (Number(v) || 0) * 60000; arm(); });
    locked.subscribe((v) => { isLocked = v; arm(); });

    for (const ev of ['pointerdown', 'keydown', 'pointermove', 'wheel']) {
        window.addEventListener(ev, arm, { passive: true });
    }
}
