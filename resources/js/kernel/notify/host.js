// Kernel notify host: pulls notifications, lets one tab present them (toast, OS notification, sound), and keeps the unread count. Docs: docs/00-reference/50-workspace/45-notifications.md.
import { writable } from 'svelte/store';
import { tSync } from '@dlabsos/i18n';
import { toast } from '../desktop/toastStore.js';
import { openIntent } from '../desktop/intentStore.js';
import { playMessageTone, unlockNotifySound } from './sound.js';
import { decide } from './decide.js';

const BASE = '/api/sdk/v1/notifications';
const POLL_MS = 20_000;
const POLL_WITH_ECHO_MS = 60_000;
const BOOT_SHOWN = 5;
const SEEN_MAX = 500;
const VARIANT = { info: 'info', success: 'success', warning: 'warn', error: 'danger' };

const LOCK = 'dlabsos-notify-presenter';
const DEFAULT_PREFS = { toast: true, os: true, sound: true, dnd: { manual: false }, packages: {} };

const unread = writable(0);
const changeListeners = new Set();
const filters = new Map();
const seen = new Set();
let prefs = DEFAULT_PREFS;
let osDaemonRunning = false;
let cursor = null;
let leader = typeof navigator === 'undefined' || !navigator.locks;
let waiting = null;
let holder = null;
let started = false;
let pulling = null;
let again = false;
const channel = typeof BroadcastChannel === 'undefined' ? null : new BroadcastChannel('dlabsos-notify');

async function call(path = '', init = {}) {
    const response = await fetch(`${BASE}${path}`, {
        ...init,
        headers: { Accept: 'application/json', 'X-DLabsOS-Request': '1', ...(init.body ? { 'Content-Type': 'application/json' } : {}) },
        body: init.body ? JSON.stringify(init.body) : undefined,
    });
    if (!response.ok) throw new Error(`notifications ${path || '/'} → ${response.status}`);
    return response.json();
}

function remember(id) {
    seen.add(id);
    if (seen.size > SEEN_MAX) seen.delete(seen.values().next().value);
}

function text(n, field) {
    const key = n[`${field}_key`];
    if (!key) return n[field] ?? '';
    const [ns, raw] = key.includes('::') ? key.split('::', 2) : ['kernel', key];
    return tSync(raw, n.params ?? {}, ns);
}

function focused() {
    return document.visibilityState === 'visible' && document.hasFocus();
}

function osAllowed() {
    return typeof Notification !== 'undefined' && Notification.permission === 'granted';
}

function verdict(n) {
    let result = 'show';
    for (const filter of filters.get(n.source) ?? []) {
        try {
            const v = filter(n);
            if (v === 'silent' || v === 'drop') result = 'silent';
            else if (v === 'mute' && result === 'show') result = v;
        } catch (err) {
            console.error(`[notify] ${n.source} filter failed`, err);
        }
    }
    return result;
}

function open(n) {
    try { window.focus(); } catch { /* not focusable */ }
    if (n.intent?.slug) openIntent(n.intent);
    if (n.id) markRead([n.id]);
}

function present(n) {
    const pkg = prefs.packages?.[n.source] ?? {};
    const off = pkg.enabled === false || pkg.kinds?.[n.kind] === false;
    const channels = decide(n, { prefs, filter: verdict(n), focused: focused(), osAllowed: osAllowed(), now: new Date() });
    const title = text(n, 'title');
    const body = text(n, 'body');

    if (channels.toast) {
        toast({
            title,
            message: body,
            variant: VARIANT[n.level] ?? 'info',
            duration: Number.isFinite(n.meta?.duration_ms) ? n.meta.duration_ms : n.priority === 'high' ? 0 : 6000,
            action: n.intent?.slug ? { label: tSync('notify.open'), onClick: () => open(n) } : undefined,
        });
    }
    if (channels.os) {
        if (osDaemonRunning && n.transient) {
            const clickUrl = n.intent ? `${window.location.origin}/?intent=${encodeURIComponent(JSON.stringify(n.intent))}` : window.location.origin;
            call('/os-send', {
                method: 'POST',
                body: { title, body, click_url: clickUrl, tag: `${n.source}:${n.group_key ?? n.id ?? n.kind}`, sound: channels.sound, is_call: n.kind === 'call' },
            }).catch(() => {});
        } else if (!osDaemonRunning) {
            try {
                const os = new Notification(title, { body, tag: `${n.source}:${n.group_key ?? n.id ?? n.kind}`, renotify: true });
                os.onclick = () => { os.close(); open(n); };
            } catch (err) {
                console.warn('[notify] OS notification failed', err);
            }
        }
    }
    if (channels.sound) playMessageTone();

    return { ...channels, off };
}

function emit(items) {
    for (const cb of changeListeners) {
        try { cb(items); } catch (err) { console.error('[notify] change listener failed', err); }
    }
}

async function accept(items, { boot = false } = {}) {
    const fresh = items.filter((n) => !seen.has(n.id));
    fresh.forEach((n) => remember(n.id));
    if (fresh.length === 0) return;
    emit(fresh);
    if (!leader) return;

    // Delivered = handled by the presenting tab, shown or held by prefs; boot replays only what arrived with no tab open.
    (boot ? fresh.slice(-BOOT_SHOWN) : fresh).forEach((n) => present(n));
    if (boot && fresh.length > BOOT_SHOWN) {
        toast({ message: tSync('notify.summary', { count: fresh.length - BOOT_SHOWN }), variant: 'info' });
    }
    call('/delivered', { method: 'POST', body: { ids: fresh.map((n) => n.id) } }).catch(() => {});
}

async function pullOnce() {
    try {
        const boot = cursor === null;
        const data = await call(`/feed${boot ? '' : `?after=${encodeURIComponent(cursor)}`}`);
        cursor = data.cursor ?? cursor;
        unread.set(data.unread ?? 0);
        await accept(data.items ?? [], { boot });
    } catch (err) {
        console.warn('[notify] feed unavailable', err);
    }
}

/** An event arriving while a pull is in flight runs one more pull, so nothing waits for the next poll. */
function pull() {
    if (pulling) {
        again = true;
        return pulling;
    }
    pulling = (async () => {
        do {
            again = false;
            await pullOnce();
        } while (again);
        pulling = null;
    })();
    return pulling;
}

/** Wakes every tab's host, so the presenting tab shows what another tab just sent. */
export function nudge() {
    channel?.postMessage('pull');
    return pull();
}

async function refreshUnread() {
    try { unread.set((await call('/unread-count')).count ?? 0); } catch { /* next pull corrects it */ }
}

async function refreshPrefs() {
    try { prefs = await call('/prefs'); } catch { /* keep the last known prefs */ }
}

async function refreshOsStatus() {
    try {
        const res = await call('/os-status');
        osDaemonRunning = !!res?.daemon_running;
    } catch {
        osDaemonRunning = false;
    }
}

function sendPresence() {
    if (!leader) return;
    call('/presence', { method: 'POST', body: { focused: focused() } }).catch(() => {});
}

export async function changed() {
    await refreshUnread();
    emit([]);
}

export async function markRead(ids) {
    await call('/read', { method: 'POST', body: ids === 'all' ? { all: true } : { ids } }).catch(() => {});
    await changed();
}

/** Transient notifications (incoming calls) are presented without a row; null in a tab that does not present. */
export function presentLocal(n) {
    return leader ? present(n) : null;
}

export function addFilter(slug, fn) {
    if (!filters.has(slug)) filters.set(slug, new Set());
    filters.get(slug).add(fn);
    return () => filters.get(slug)?.delete(fn);
}

export function onNotificationsChange(cb) {
    changeListeners.add(cb);
    return () => changeListeners.delete(cb);
}

export function setPrefs(next) {
    prefs = next;
    emit([]);
}

export async function requestPermission() {
    if (typeof Notification === 'undefined') return 'unsupported';
    unlockNotifySound();
    return Notification.permission === 'default' ? Notification.requestPermission() : Notification.permission;
}

export function permission() {
    if (osDaemonRunning) return 'granted';
    return typeof Notification === 'undefined' ? 'unsupported' : Notification.permission;
}

/**
 * The presenter holds the Web Lock until its tab closes or a focused tab steals it, so banners land where the user looks.
 * Resolves true when this request got the lock; a queued request resolves only when granted.
 */
function hold(options = {}) {
    const ctrl = options.steal || options.ifAvailable ? null : new AbortController();
    if (ctrl) {
        waiting?.abort();
        waiting = ctrl;
    }
    const token = {};
    let granted = false;
    return new Promise((resolve) => {
        navigator.locks.request(LOCK, ctrl ? { signal: ctrl.signal } : options, (lock) => {
            resolve(!!lock);
            if (!lock) return undefined;
            granted = true;
            if (waiting && waiting !== ctrl) waiting.abort();
            waiting = null;
            holder = token;
            leader = true;
            return new Promise(() => {});
        }).catch(() => {
            resolve(false);
            // Only the current grant losing the lock demotes this tab; an older grant this tab stole from itself does not.
            if (!granted || holder !== token) return;
            holder = null;
            leader = false;
            hold();
        });
    });
}

export function stopRingtone() {
    return call('/ringtone-stop', { method: 'POST' }).catch(() => {});
}

export const notifyHost = { unread: { subscribe: unread.subscribe }, pull, nudge, refreshUnread, changed, markRead, presentLocal, addFilter, onNotificationsChange, setPrefs, requestPermission, permission, stopRingtone };

export async function initNotifyHost() {
    if (started) return;
    started = true;

    if (!leader) {
        if (!(await hold(focused() ? { steal: true } : { ifAvailable: true }))) hold();
        window.addEventListener('focus', () => { if (!leader) hold({ steal: true }); });
    }
    if (channel) channel.onmessage = () => pull();

    // A real gesture is the only moment browsers grant permission or unlock audio.
    document.addEventListener('pointerdown', () => {
        unlockNotifySound();
        if (permission() === 'default' && prefs.os !== false) Notification.requestPermission().catch(() => {});
    }, { capture: true, once: true });

    await refreshPrefs();
    await refreshOsStatus();
    sendPresence();
    await pull();

    const echo = typeof window !== 'undefined' ? window.Echo : undefined;
    if (echo) echo.channel('notifications').listen('.notification.created', () => pull());
    setInterval(() => { refreshPrefs(); refreshOsStatus(); sendPresence(); pull(); }, echo ? POLL_WITH_ECHO_MS : POLL_MS);
    setInterval(() => { sendPresence(); }, 15_000);
    window.addEventListener('focus', () => sendPresence());
    window.addEventListener('blur', () => sendPresence());
    document.addEventListener('visibilitychange', () => {
        sendPresence();
        if (document.visibilityState === 'visible') pull();
    });
}
