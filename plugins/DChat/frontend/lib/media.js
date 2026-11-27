// Pure file/media detection and formatting (thumbnail, voice note, size, jumbo emoji, call support), with no state/p2p. The voice file name `dchat-voice-<ms>.webm` is a contract and MUST stay as is.

/** Voice note file name `dchat-voice-<ms>.webm` → {voice, durationMs}. */
export function parseVoiceName(name) {
    const m = /^dchat-voice-(\d+)\.webm$/.exec(name || '');
    return m ? { voice: true, durationMs: Number(m[1]) } : { voice: false, durationMs: 0 };
}

/** Image/video classification for thumbnail + lightbox. A voice `.webm` MUST be checked first via parseVoiceName; here `.webm` counts as video. */
export function mediaKind(name, mime = '') {
    const ext = ((name || '').split('.').pop() || '').toLowerCase();
    if (mime.startsWith('image/') || ['jpg', 'jpeg', 'png', 'gif', 'webp', 'avif', 'bmp'].includes(ext)) return 'image';
    if (mime.startsWith('video/') || ['mp4', 'webm', 'mov', 'm4v', 'ogv'].includes(ext)) return 'video';
    return null;
}

const DOC_KINDS = {
    pdf: 'pdf',
    docx: 'docx',
    xlsx: 'spreadsheet', xls: 'spreadsheet', csv: 'spreadsheet', ods: 'spreadsheet',
    txt: 'text', md: 'text', log: 'text', json: 'text', xml: 'text', yml: 'text', yaml: 'text',
    sql: 'text', ini: 'text', conf: 'text',
};

/** Document preview kind from the file extension; null = cannot preview, download only. */
export function docPreviewKind(name) {
    const parts = (name || '').split('.');
    if (parts.length < 2) return null;
    return DOC_KINDS[parts.pop().toLowerCase()] ?? null;
}

/** Human-readable byte size: B / KB / MB (1 decimal). */
export function fmtSize(n) {
    if (n == null) return '';
    if (n < 1024) return `${n} B`;
    if (n < 1048576) return `${(n / 1024).toFixed(1)} KB`;
    return `${(n / 1048576).toFixed(1)} MB`;
}

/**
 * Media call capability here. `getUserMedia`/`getDisplayMedia` exist ONLY in a secure context (https/localhost); over `http://IP:port` `navigator.mediaDevices` is undefined and calling it throws. The call buttons use this to disable themselves with a clear reason instead of failing silently.
 * @returns {{ secure:boolean, userMedia:boolean, displayMedia:boolean }}
 */
export function mediaSupport() {
    const secure = typeof window !== 'undefined' && window.isSecureContext === true;
    const md = typeof navigator !== 'undefined' ? navigator.mediaDevices : undefined;
    return {
        secure,
        userMedia: !!(md && md.getUserMedia),
        displayMedia: !!(md && md.getDisplayMedia),
    };
}

/**
 * Reason the call of `kind` cannot run here, or `''` when it can.
 * @param {'voice'|'camera'|'screen'} kind
 */
export function callSupportReason(kind, t) {
    const s = mediaSupport();
    if (kind === 'screen') {
        if (!s.secure) return t('media.screenInsecure');
        if (!s.displayMedia) return t('media.screenUnsupported');
        return '';
    }
    if (!s.secure || !s.userMedia) return t('media.callInsecure');
    return '';
}

/** Reason voice recording cannot run here, or `''` when it can. Separate from `callSupportReason` because the mic button is not gated: it stays pressable, and the generic error path would blame a blocked microphone when the real cause is an insecure context (`navigator.mediaDevices` undefined throws a TypeError into the same catch). */
export function recordSupportReason(t) {
    const s = mediaSupport();
    if (!s.secure || !s.userMedia) {
        return t('media.recordInsecure');
    }
    return '';
}

/** Emoji-only message (≤8 chars, all pictographic) → render jumbo. */
export function isEmojiOnly(t) {
    if (!t) return false;
    const s = t.trim();
    if (!s || s.length > 8) return false;
    try {
        return /^(?:\p{Extended_Pictographic}|\p{Emoji_Component}|️|‍)+$/u.test(s) && /\p{Extended_Pictographic}/u.test(s);
    } catch (_) {
        return false;
    }
}

/** Settings path to name when the desktop app is refused camera/microphone; null in a browser, which owns the prompt. */
export function desktopPrivacySettingsKey(win = globalThis.window) {
    const os = win?.__DLABS_DESKTOP__?.os;
    if (!os) return null;
    if (os === 'macos') return 'desktop.privacy.macos';
    if (os === 'windows') return 'desktop.privacy.windows';
    return 'desktop.privacy.linux';
}

/** Refused camera/microphone: the desktop app points at the OS privacy settings, a browser at its own site settings. */
export function mediaBlockedMessage(t, browserKey, desktopKey, win = globalThis.window) {
    const settingsKey = desktopPrivacySettingsKey(win);
    return settingsKey ? t(desktopKey, { settings: t(settingsKey) }) : t(browserKey);
}

/** Privacy pane to offer when a call or voice note was refused: `camera` for video, `microphone` otherwise; null outside the desktop app. */
export function desktopPrivacyPane(kind, win = globalThis.window) {
    if (!win?.__DLABS_DESKTOP__?.canOpenPrivacySettings) return null;
    return kind === 'camera' ? 'camera' : 'microphone';
}

/** Opens that pane in the OS settings, like a native app's "Open Settings" button. */
export function openPrivacySettings(pane, win = globalThis.window) {
    return win?.__DLABS_DESKTOP__?.openPrivacySettings?.(pane) ?? Promise.resolve(false);
}
