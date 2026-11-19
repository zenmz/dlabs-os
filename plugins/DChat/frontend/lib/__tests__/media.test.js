// Unit test lib/media.js — deteksi voice/gambar/video + format ukuran + emoji-jumbo.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseVoiceName, mediaKind, docPreviewKind, fmtSize, isEmojiOnly, recordSupportReason } from '../media.js';

test('docPreviewKind: dokumen yang bisa di-preview', () => {
    assert.equal(docPreviewKind('Laporan.PDF'), 'pdf');
    assert.equal(docPreviewKind('surat.docx'), 'docx');
    assert.equal(docPreviewKind('rekap.xlsx'), 'spreadsheet');
    assert.equal(docPreviewKind('data.csv'), 'spreadsheet');
    assert.equal(docPreviewKind('catatan.txt'), 'text');
});

test('docPreviewKind: format lain tetap unduh', () => {
    assert.equal(docPreviewKind('slide.pptx'), null);
    assert.equal(docPreviewKind('arsip.zip'), null);
    assert.equal(docPreviewKind('halaman.html'), null);
    assert.equal(docPreviewKind('tanpa-ekstensi'), null);
    assert.equal(docPreviewKind(''), null);
});

test('parseVoiceName: nama voice DChat → {voice, durationMs}', () => {
    assert.deepEqual(parseVoiceName('dchat-voice-4200.webm'), { voice: true, durationMs: 4200 });
    assert.deepEqual(parseVoiceName('foto.png'), { voice: false, durationMs: 0 });
});

test('mediaKind: image dari ekstensi & mime', () => {
    assert.equal(mediaKind('a.png'), 'image');
    assert.equal(mediaKind('a.unknown', 'image/webp'), 'image');
});

test('mediaKind: video dari ekstensi & mime', () => {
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

test('isEmojiOnly: emoji murni vs teks', () => {
    assert.equal(isEmojiOnly('😀'), true);
    assert.equal(isEmojiOnly('😀👍'), true);
    assert.equal(isEmojiOnly('halo'), false);
    assert.equal(isEmojiOnly('😀 teks'), false);
    assert.equal(isEmojiOnly(''), false);
});

/** Pasang window/navigator palsu; kembalikan fungsi pemulih. */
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

// recordSupportReason — dipisah dari callSupportReason karena tombol mic TIDAK digerbang
// seperti tombol call. Kalau konteks tak aman malah menghasilkan pesan "Akses mikrofon
// diblokir — izinkan di pengaturan browser", itu diagnosis salah yang mengirim user mencari
// izin yang tak pernah ditolak siapa pun. Uji ini menjaga alasannya menunjuk sebab yang benar.
test('recordSupportReason: konteks tak aman → alasan menyebut https/localhost, bukan izin', () => {
    // `globalThis.navigator` di Node 22 punya getter saja — assign biasa melempar TypeError.
    const asal = pasangLingkungan({ isSecureContext: false }, {});
    try {
        const r = recordSupportReason();
        assert.match(r, /koneksi aman/);
        assert.match(r, /https:\/\/|localhost/);
        assert.equal(/diblokir|izin/i.test(r), false, 'jangan menuduh izin browser');
    } finally { asal(); }
});

test('recordSupportReason: konteks aman + getUserMedia ada → tak ada alasan', () => {
    const asal = pasangLingkungan({ isSecureContext: true }, { mediaDevices: { getUserMedia() {}, getDisplayMedia() {} } });
    try {
        assert.equal(recordSupportReason(), '');
    } finally { asal(); }
});
