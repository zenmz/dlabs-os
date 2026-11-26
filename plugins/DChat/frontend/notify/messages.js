// Message notifications run from boot.js, so they work while the DChat window is closed; the kernel notify host presents them.
import { get } from 'svelte/store';
import {
    claimMessage, describeMessage, isQuietMessage, messageFromChange, messageFromMailbox, messageId,
    notifyMode, readNotifyDirectory, readNotifyPrefs,
} from '../lib/chatNotify.js';

const SEEN_MAX = 500;

const seen = new Set();
let viewing = { windowId: null, topic: null };

/** The main window reports the conversation it shows, so that conversation does not notify while read. */
export function reportViewingConversation(windowId, topic) {
    viewing = { windowId, topic: topic ?? null };
}

export function releaseViewingConversation(windowId) {
    if (viewing.windowId === windowId) viewing = { windowId: null, topic: null };
}

export function notificationPermission() {
    return typeof Notification === 'undefined' ? 'unsupported' : Notification.permission;
}

/** Must run inside a click: browsers ignore or quietly block prompts without a user gesture. */
export async function requestNotificationPermission() {
    if (typeof Notification === 'undefined') return 'unsupported';
    try { return await Notification.requestPermission(); } catch (_) { return Notification.permission; }
}

function remember(id) {
    if (seen.has(id)) return false;
    seen.add(id);
    if (seen.size > SEEN_MAX) seen.delete(seen.values().next().value);
    return true;
}

function focusState(ctx) {
    const pageFocused = document.visibilityState === 'visible' && document.hasFocus();
    let dchatFocused = false;
    if (viewing.windowId && ctx.windows) {
        try { dchatFocused = get(ctx.windows.focused(viewing.windowId)); } catch (_) { /* window gone */ }
    }
    return { pageFocused, dchatFocused, viewingTopic: viewing.topic };
}

function handle(ctx, msg, fromDoc = false) {
    if (!msg) return;
    const directory = readNotifyDirectory(localStorage);
    // Doc changes come from every package; only DChat's own conversations count.
    if (fromDoc && !directory.conversations[msg.topic]) return;
    const id = messageId(msg);
    if (!remember(id)) return;
    const now = Date.now();
    if (isQuietMessage(msg, directory, now)) return;

    const mode = notifyMode(focusState(ctx), msg.topic);
    if (mode === 'none') return;
    if (!claimMessage(localStorage, id, now)) return;

    const prefs = readNotifyPrefs(localStorage);
    const t = get(ctx.t);
    const { title, body } = describeMessage(msg, directory, prefs, (key, params) => t(key, params));
    ctx.notify.send({
        kind: 'message',
        title,
        body,
        dedupe_key: id,
        group_key: msg.topic,
        icon: 'message-circle',
        intent: { slug: 'dchat', args: { topic: msg.topic } },
        present: mode === 'sound' || !prefs.desktop ? (prefs.sound ? 'sound' : 'silent') : 'auto',
    }).catch((err) => console.warn('[dchat] notification not sent', err));
}

/** DChat's sound switch applies on top of the central preferences; its desktop switch is applied when sending. */
function filter(n) {
    return n.kind === 'message' && !readNotifyPrefs(localStorage).sound ? 'mute' : 'show';
}

/** @returns stop() */
export function startMessageNotify(ctx) {
    const stops = [
        ctx.notify.onPresent(filter),
        ctx.p2p.mailbox('dchat').on((e) => handle(ctx, messageFromMailbox(e))),
        ctx.p2p.on('change', (e) => handle(ctx, messageFromChange(e), true)),
    ];
    return () => stops.forEach((stop) => stop?.());
}
