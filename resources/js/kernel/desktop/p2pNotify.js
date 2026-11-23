// Lives in the kernel so DChat messages notify while the DChat window is closed; DChat feeds it through lib/chatNotify.js.
import { get } from 'svelte/store';
import p2p from '../p2p/client.js';
import { tSync } from '../lib/i18n/index.js';
import { warn } from '../lib/log.js';
import {
    claimMessage, describeMessage, isQuietMessage, messageFromChange, messageFromMailbox, messageId,
    notifyMode, readNotifyDirectory, readNotifyPrefs,
} from '../lib/chatNotify.js';
import { playMessageTone, unlockNotifySound } from '../lib/notifySound.js';
import { windowFocused, openWindow } from './windowStore.js';

const DCHAT_SLUG = 'dchat';
const SEEN_MAX = 500;

let started = false;
const seen = new Set();
let viewing = { windowId: null, topic: null };
let pendingTopic = null;
const openListeners = new Set();

/** DChat reports which conversation its main window shows, so that conversation does not notify while read. */
export function reportViewingConversation(windowId, topic) {
    viewing = { windowId, topic: topic ?? null };
}

export function releaseViewingConversation(windowId) {
    if (viewing.windowId === windowId) viewing = { windowId: null, topic: null };
}

/** Takes (and clears) the conversation a notification click asked for before DChat was mounted. */
export function takePendingConversation() {
    const topic = pendingTopic;
    pendingTopic = null;
    return topic;
}

/** A mounted DChat window opens the conversation a notification click asks for. @returns unsubscribe() */
export function onOpenConversation(cb) {
    openListeners.add(cb);
    return () => openListeners.delete(cb);
}

export function notificationPermission() {
    return typeof Notification === 'undefined' ? 'unsupported' : Notification.permission;
}

/** Must run inside a click: browsers ignore or quietly block prompts without a user gesture. */
export async function requestNotificationPermission() {
    if (typeof Notification === 'undefined') return 'unsupported';
    try { return await Notification.requestPermission(); } catch (_) { return Notification.permission; }
}

function openConversation(topic) {
    try { window.focus(); } catch (_) {}
    try { openWindow({ pluginSlug: DCHAT_SLUG }); } catch (e) { warn('p2pNotify', 'failed to open DChat window from notification', e); }
    if (openListeners.size) openListeners.forEach((cb) => { try { cb(topic); } catch (_) {} });
    else pendingTopic = topic;
}

function remember(id) {
    if (seen.has(id)) return false;
    seen.add(id);
    if (seen.size > SEEN_MAX) seen.delete(seen.values().next().value);
    return true;
}

function focusState() {
    const pageFocused = document.visibilityState === 'visible' && document.hasFocus();
    let dchatFocused = false;
    if (viewing.windowId) {
        try { dchatFocused = get(windowFocused(viewing.windowId)); } catch (_) {}
    }
    return { pageFocused, dchatFocused, viewingTopic: viewing.topic };
}

function showNotification(msg, directory, prefs) {
    if (notificationPermission() !== 'granted') return;
    const { title, body } = describeMessage(msg, directory, prefs, (key, params) => tSync(key, params));
    try {
        const n = new Notification(title, { body, tag: `dchat:${msg.topic}`, renotify: true });
        n.onclick = () => { n.close(); openConversation(msg.topic); };
    } catch (_) { /* some platforms refuse page-created notifications */ }
}

function handle(msg, fromDoc = false) {
    if (!msg) return;
    const directory = readNotifyDirectory(localStorage);
    // Doc changes come from every package; only DChat's own conversations count.
    if (fromDoc && !directory.conversations[msg.topic]) return;
    const id = messageId(msg);
    if (!remember(id)) return;
    const now = Date.now();
    if (isQuietMessage(msg, directory, now)) return;

    const mode = notifyMode(focusState(), msg.topic);
    if (mode === 'none') return;
    if (!claimMessage(localStorage, id, now)) return;

    const prefs = readNotifyPrefs(localStorage);
    if (prefs.sound) playMessageTone();
    if (mode === 'notify' && prefs.desktop) showNotification(msg, directory, prefs);
}

export function initP2pNotify() {
    if (started) return;
    started = true;

    // The audio context and the permission prompt both need a user gesture, so the first click unlocks them.
    const unlock = () => {
        unlockNotifySound();
        if (notificationPermission() === 'default' && readNotifyPrefs(localStorage).desktop) {
            requestNotificationPermission();
        }
        window.removeEventListener('pointerdown', unlock, true);
    };
    window.addEventListener('pointerdown', unlock, true);

    p2p.mailbox(DCHAT_SLUG).on((e) => handle(messageFromMailbox(e)));
    p2p.on('change', (e) => handle(messageFromChange(e), true));
}
