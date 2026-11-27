// Unit test for lib/media.js: voice/image/video detection, size format, emoji-jumbo.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseVoiceName, mediaKind, docPreviewKind, fmtSize, isEmojiOnly, recordSupportReason, mediaBlockedMessage, desktopPrivacyPane } from '../media.js';

test('docPreviewKind: previewable documents', () => {
    assert.equal(docPreviewKind('Laporan.PDF'), 'pdf');
    assert.equal(docPreviewKind('surat.docx'), 'docx');
    assert.equal(docPreviewKind('rekap.xlsx'), 'spreadsheet');
    assert.equal(docPreviewKind('data.csv'), 'spreadsheet');
    assert.equal(docPreviewKind('catatan.txt'), 'text');
});

test('docPreviewKind: other formats still download', () => {
    assert.equal(docPreviewKind('slide.pptx'), null);
    assert.equal(docPreviewKind('arsip.zip'), null);
    assert.equal(docPreviewKind('halaman.html'), null);
    assert.equal(docPreviewKind('tanpa-ekstensi'), null);
    assert.equal(docPreviewKind(''), null);
});

test('parseVoiceName: DChat voice name → {voice, durationMs}', () => {
    assert.deepEqual(parseVoiceName('dchat-voice-4200.webm'), { voice: true, durationMs: 4200 });
    assert.deepEqual(parseVoiceName('foto.png'), { voice: false, durationMs: 0 });
});

test('mediaKind: image from extension & mime', () => {
    assert.equal(mediaKind('a.png'), 'image');
    assert.equal(mediaKind('a.unknown', 'image/webp'), 'image');
});

test('mediaKind: video from extension & mime', () => {
    assert.equal(mediaKind('a.mp4'), 'video');
    assert.equal(mediaKind('a.bin', 'video/mp4'), 'video');
});

test('mediaKind: non-media → null', () => {
    assert.equal(mediaKind('doc.pdf'), null);
});

test('fmtSize: B/KB/MB', () => {
    assert.equal(fmtSize(512), '512 B');
    assert.equal(fmtSize(2048), '2.0 KB');
    assert.equal(fmtSize(1572864), '1.5 MB');
    assert.equal(fmtSize(null), '');
});

test('isEmojiOnly: pure emoji vs text', () => {
    assert.equal(isEmojiOnly('😀'), true);
    assert.equal(isEmojiOnly('😀👍'), true);
    assert.equal(isEmojiOnly('halo'), false);
    assert.equal(isEmojiOnly('😀 teks'), false);
    assert.equal(isEmojiOnly(''), false);
});

/** Install a fake window/navigator; return the restore function. */
function pasangLingkungan(win, nav) {
    const dW = Object.getOwnPropertyDescriptor(globalThis, 'window');
    const dN = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
    Object.defineProperty(globalThis, 'window', { value: win, configurable: true, writable: true });
    Object.defineProperty(globalThis, 'navigator', { value: nav, configurable: true, writable: true });
    return () => {
        if (dW) Object.defineProperty(globalThis, 'window', dW); else delete globalThis.window;
        if (dN) Object.defineProperty(globalThis, 'navigator', dN); else delete globalThis.navigator;
    };
}

// recordSupportReason is separate from callSupportReason because the mic button is NOT gated like the call
// button; blaming browser permission in an insecure context sends users hunting for a denial nobody made.
test('recordSupportReason: insecure context → secure-context reason, not a permission one', () => {
    // `globalThis.navigator` in Node 22 is getter-only; plain assignment throws TypeError.
    const asal = pasangLingkungan({ isSecureContext: false }, {});
    try {
        assert.equal(recordSupportReason((k) => k), 'media.recordInsecure');
    } finally { asal(); }
});

test('recordSupportReason: secure context + getUserMedia present → no reason', () => {
    const asal = pasangLingkungan({ isSecureContext: true }, { mediaDevices: { getUserMedia() {}, getDisplayMedia() {} } });
    try {
        assert.equal(recordSupportReason((k) => k), '');
    } finally { asal(); }
});

test('mediaBlockedMessage: the desktop app names the OS privacy settings, a browser its own settings', () => {
    const t = (key, params) => (params ? `${key}|${params.settings}` : key);
    assert.equal(mediaBlockedMessage(t, 'browser', 'desktop', {}), 'browser');
    assert.equal(mediaBlockedMessage(t, 'browser', 'desktop', { __DLABS_DESKTOP__: { os: 'macos' } }), 'desktop|desktop.privacy.macos');
    assert.equal(mediaBlockedMessage(t, 'browser', 'desktop', { __DLABS_DESKTOP__: { os: 'windows' } }), 'desktop|desktop.privacy.windows');
    assert.equal(mediaBlockedMessage(t, 'browser', 'desktop', { __DLABS_DESKTOP__: { os: 'linux' } }), 'desktop|desktop.privacy.linux');
});

test('desktopPrivacyPane: only the desktop app that can open settings offers a pane, camera for video calls', () => {
    const app = { __DLABS_DESKTOP__: { os: 'macos', canOpenPrivacySettings: true } };
    assert.equal(desktopPrivacyPane('camera', app), 'camera');
    assert.equal(desktopPrivacyPane('voice', app), 'microphone');
    assert.equal(desktopPrivacyPane('voice', { __DLABS_DESKTOP__: { os: 'linux', canOpenPrivacySettings: false } }), null);
    assert.equal(desktopPrivacyPane('voice', {}), null);
});
