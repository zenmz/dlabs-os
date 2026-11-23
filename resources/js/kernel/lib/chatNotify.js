// Shared by the kernel notifier and DChat: DChat writes these keys, the kernel reads them while the DChat window is closed.

export const NOTIFY_DIRECTORY_KEY = 'dlabsos.dchat.notify.directory';
export const NOTIFY_PREFS_KEY = 'dlabsos.dchat.notify.prefs';
export const NOTIFY_LOCK_KEY = 'dlabsos.dchat.notify.lock';
export const DEFAULT_NOTIFY_PREFS = Object.freeze({ desktop: true, sound: true, preview: true });

// Joining a conversation replays its history as change events; anything older than this is history, not news.
export const MAX_MESSAGE_AGE_MS = 24 * 60 * 60 * 1000;
const LOCK_TTL_MS = 10000;
const PREVIEW_MAX = 140;

function readJson(storage, key) {
    try {
        const raw = storage?.getItem(key);
        return raw ? JSON.parse(raw) : null;
    } catch (_) {
        return null;
    }
}

function writeJson(storage, key, value) {
    try { storage?.setItem(key, JSON.stringify(value)); } catch (_) {}
}

export function readNotifyPrefs(storage) {
    const saved = readJson(storage, NOTIFY_PREFS_KEY) || {};
    const prefs = { ...DEFAULT_NOTIFY_PREFS };
    for (const key of Object.keys(prefs)) if (typeof saved[key] === 'boolean') prefs[key] = saved[key];
    return prefs;
}

export function writeNotifyPrefs(storage, prefs) {
    writeJson(storage, NOTIFY_PREFS_KEY, { ...readNotifyPrefs(storage), ...prefs });
}

/** @returns {{ self: string|null, muted: string[], conversations: Record<string, {title: string, group: boolean}>, names: Record<string, string> }} */
export function readNotifyDirectory(storage) {
    const d = readJson(storage, NOTIFY_DIRECTORY_KEY) || {};
    return {
        self: typeof d.self === 'string' ? d.self : null,
        muted: Array.isArray(d.muted) ? d.muted : [],
        conversations: d.conversations && typeof d.conversations === 'object' ? d.conversations : {},
        names: d.names && typeof d.names === 'object' ? d.names : {},
    };
}

export function writeNotifyDirectory(storage, directory) {
    writeJson(storage, NOTIFY_DIRECTORY_KEY, directory);
}

// A value that is not JSON is still encrypted (key not registered yet); its text must never reach the screen.
function parseValue(value) {
    if (typeof value !== 'string') return value ?? null;
    try { return JSON.parse(value); } catch (_) { return { locked: true }; }
}

/** A doc change event `msg:{author}:{ts}` as an incoming message, or null. */
export function messageFromChange(evt) {
    const key = evt?.key;
    if (!evt?.topic || typeof key !== 'string' || !key.startsWith('msg:')) return null;
    const value = parseValue(evt.value);
    if (!value || typeof value !== 'object') return null;
    const rest = key.slice(4);
    const idx = rest.lastIndexOf(':');
    if (idx <= 0) return null;
    const ts = Number(rest.slice(idx + 1));
    if (!Number.isFinite(ts)) return null;
    return { topic: evt.topic, author: rest.slice(0, idx), ts, value };
}

/** A DChat mailbox event (`msg` for 1:1, `gmsg` for group copies) as an incoming message, or null. */
export function messageFromMailbox(evt) {
    if (evt?.type !== 'msg' && evt?.type !== 'gmsg') return null;
    const p = evt.payload;
    if (!p || typeof p !== 'object' || !p.topic || !p.author || p.ts == null) return null;
    const ts = Number(p.ts);
    if (!Number.isFinite(ts)) return null;
    const { topic, author, ts: _ts, ...value } = p;
    return { topic, author, ts, value };
}

export function messageId(msg) {
    return `${msg.topic}:${msg.author}:${msg.ts}`;
}

export function isQuietMessage(msg, directory, now) {
    if (!msg) return true;
    if (directory.self && msg.author === directory.self) return true;
    if (directory.muted.includes(msg.topic)) return true;
    const v = msg.value || {};
    if (v.sys || v.edited || v.deleted) return true;
    return now - msg.ts > MAX_MESSAGE_AGE_MS;
}

function shortId(id) {
    return id ? String(id).slice(0, 8) : '?';
}

/** Title and body of the OS notification; `t(key, params)` resolves kernel strings. */
export function describeMessage(msg, directory, prefs, t) {
    const conv = directory.conversations[msg.topic];
    const sender = directory.names[msg.author] || shortId(msg.author);
    const group = !!conv?.group;
    const title = group ? `${conv.title || t('p2pNotify.group')} · ${sender}` : sender;
    if (!prefs.preview) return { title, body: t('p2pNotify.newMessage') };

    const v = msg.value || {};
    let body;
    if (v.file) {
        body = v.file.voice ? t('p2pNotify.voice')
            : v.file.media === 'image' ? t('p2pNotify.photo')
            : v.file.media === 'video' ? t('p2pNotify.video')
            : t('p2pNotify.file', { name: v.file.name || '' });
    } else if (v.invite) {
        body = t('p2pNotify.invite', { title: v.invite.title || '' });
    } else if (v.card) {
        body = t('p2pNotify.card');
    } else if (typeof v.text === 'string' && v.text.trim()) {
        body = v.text.trim();
    } else {
        body = t('p2pNotify.newMessage');
    }
    if (body.length > PREVIEW_MAX) body = body.slice(0, PREVIEW_MAX - 1) + '…';
    return { title, body };
}

export function notifyMode({ pageFocused, dchatFocused, viewingTopic }, topic) {
    if (!pageFocused || !dchatFocused) return 'notify';
    return viewingTopic === topic ? 'none' : 'sound';
}

/** One tab per message: the first tab to claim `id` wins, so several open tabs play one tone. */
export function claimMessage(storage, id, now) {
    const lock = readJson(storage, NOTIFY_LOCK_KEY);
    if (lock && lock.id === id && now - Number(lock.at) < LOCK_TTL_MS) return false;
    writeJson(storage, NOTIFY_LOCK_KEY, { id, at: now });
    return true;
}
