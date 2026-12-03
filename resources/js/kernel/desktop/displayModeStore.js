// Display mode, like a laptop on a projector: `mirror` = every browser tab shows the same desktop, `extend` = each tab is its own desktop with its own windows.
// The server decides which desktop a tab is (heartbeat to /api/displays), so tabs in another browser, a private window or another device still get their own.
import { get, writable } from 'svelte/store';
import { swallow, warn } from '../lib/log.js';
import { locale, tSync } from '../lib/i18n/index.js';

const MODE_CACHE_KEY = 'workspace.displayMode.v1';
const TAB_DISPLAY_KEY = 'workspace.display.v1';
const MODE_URL = '/api/desktop-preferences/display-mode';
const HEARTBEAT_URL = '/api/displays/heartbeat';
const RELEASE_URL = '/api/displays/release';
// Well inside the server TTL; also how fast a tab in another browser follows a mode switch.
const HEARTBEAT_MS = 20_000;
const CHANNEL_NAME = 'dlabsos-displays';

export const PRIMARY_DISPLAY = '1';

// Not yet settled: matches no window, so a fresh extend-mode tab starts empty instead of flashing another desktop's windows.
export const PENDING_DISPLAY = '';

function readCachedMode() {
    try {
        return localStorage.getItem(MODE_CACHE_KEY) === 'extend' ? 'extend' : 'mirror';
    } catch {
        return 'mirror';
    }
}

function readTabDisplay() {
    try {
        return sessionStorage.getItem(TAB_DISPLAY_KEY);
    } catch {
        return null;
    }
}

function writeTabDisplay(id) {
    try {
        sessionStorage.setItem(TAB_DISPLAY_KEY, id);
    } catch {
        // sessionStorage unavailable; a reload just settles the desktop again.
    }
}

export const displayMode = writable(readCachedMode());

// null = mirror (this tab shows every window); a number string = the desktop this tab shows; PENDING_DISPLAY while settling.
export const currentDisplay = writable(get(displayMode) === 'extend' ? (readTabDisplay() ?? PENDING_DISPLAY) : null);

/** Whether a window belongs on this tab's desktop; windows saved before displays existed sit on the primary one. */
export function belongsToDisplay(win, display = get(currentDisplay)) {
    if (display === null) return true;

    return (win.display ?? PRIMARY_DISPLAY) === display;
}

// Per page load, never stored: a duplicated tab copies sessionStorage and must still count as a different tab.
const tabId = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 12)}`;
const channel = typeof BroadcastChannel !== 'undefined' ? new BroadcastChannel(CHANNEL_NAME) : null;

let timer = null;
let inFlight = false;
let beatAgain = false;
// A switch being saved: until the server stores it, replies still carry the old mode and must not undo the switch.
let savingMode = null;

function settledDisplay() {
    const display = get(currentDisplay);

    return display && display !== PENDING_DISPLAY ? display : null;
}

async function heartbeat() {
    if (inFlight) {
        beatAgain = true;
        return;
    }
    inFlight = true;
    try {
        const res = await fetch(HEARTBEAT_URL, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ tabId, display: settledDisplay(), preferred: readTabDisplay() }),
        });
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const data = await res.json();

        if (savingMode) return;
        if ((data.mode === 'mirror' || data.mode === 'extend') && data.mode !== get(displayMode)) displayMode.set(data.mode);
        if (data.mode === 'extend' && typeof data.display === 'string' && data.display) {
            writeTabDisplay(data.display);
            currentDisplay.set(data.display);
        }
    } catch (e) {
        // The tab keeps the desktop it has; the next beat retries.
        warn('displayModeStore', 'display heartbeat failed', e);
    } finally {
        inFlight = false;
        if (beatAgain) {
            beatAgain = false;
            heartbeat();
        }
    }
}

function startHeartbeat() {
    if (timer) return;
    heartbeat();
    timer = setInterval(heartbeat, HEARTBEAT_MS);
}

function stopHeartbeat() {
    clearInterval(timer);
    timer = null;
}

function applyMode(mode) {
    if (mode === 'extend') {
        if (get(currentDisplay) === null) currentDisplay.set(PENDING_DISPLAY);
        startHeartbeat();
        return;
    }
    stopHeartbeat();
    currentDisplay.set(null);
}

displayMode.subscribe((mode) => {
    try {
        localStorage.setItem(MODE_CACHE_KEY, mode);
    } catch {
        // localStorage unavailable; the server value still applies on the next load.
    }
    applyMode(mode);
});

// Same-browser tabs follow a switch at once; tabs elsewhere follow on their next heartbeat or reload.
channel?.addEventListener('message', (event) => {
    const msg = event.data;
    if (msg?.type === 'mode' && (msg.mode === 'mirror' || msg.mode === 'extend') && msg.mode !== get(displayMode)) {
        displayMode.set(msg.mode);
    }
});

if (typeof window !== 'undefined') {
    // Frees this desktop at once on close/reload instead of after the server TTL, so a reload gets the same number back.
    window.addEventListener('pagehide', () => {
        if (!timer) return;
        try {
            navigator.sendBeacon(RELEASE_URL, new Blob([JSON.stringify({ tabId })], { type: 'application/json' }));
        } catch {
            // Best effort; the claim expires on its own.
        }
    });
}

// The server is the source of truth for the mode; localStorage only avoids a flash on boot.
fetch(MODE_URL, { headers: { Accept: 'application/json' } })
    .then((r) => r.json())
    .then((data) => {
        if (savingMode) return;
        if ((data.mode === 'mirror' || data.mode === 'extend') && data.mode !== get(displayMode)) displayMode.set(data.mode);
    })
    .catch(swallow('displayModeStore', 'failed to load display mode; using the cached value'));

export function setDisplayMode(mode) {
    if (mode !== 'mirror' && mode !== 'extend') return;
    savingMode = mode;
    displayMode.set(mode);
    fetch(MODE_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ mode }),
    })
        .then(() => {
            channel?.postMessage({ type: 'mode', mode });
        })
        .catch(swallow('displayModeStore', 'failed to save display mode; still applied in this tab'))
        .finally(() => {
            if (savingMode !== mode) return;
            savingMode = null;
            // Claims made while the switch was being saved were answered under the old mode; ask again now that it is stored.
            if (mode === 'extend') heartbeat();
        });
}

// The tab title names the desktop, so the browser's tab strip tells the desktops apart.
if (typeof document !== 'undefined') {
    const baseTitle = document.title || 'DLabsOS';
    const retitle = () => {
        const display = get(currentDisplay);
        document.title = display ? tSync('display.tabTitle', { base: baseTitle, n: display }) : baseTitle;
    };
    currentDisplay.subscribe(retitle);
    locale.subscribe(retitle);
}
