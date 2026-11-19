// Deteksi & format berkas/media murni (thumbnail, voice note, ukuran, emoji-jumbo, dukungan
// call) — tanpa state/p2p. Nama file voice `dchat-voice-<ms>.webm` WAJIB identik legacy.

/** Nama file voice note `dchat-voice-<ms>.webm` → {voice, durationMs}. */
export function parseVoiceName(name) {
    const m = /^dchat-voice-(\d+)\.webm$/.exec(name || '');
    return m ? { voice: true, durationMs: Number(m[1]) } : { voice: false, durationMs: 0 };
}

/**
 * Klasifikasi gambar/video utk thumbnail + lightbox. Voice `.webm` HARUS dicek lebih dulu via
 * parseVoiceName — di sini `.webm` dianggap video.
 */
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

/** Jenis preview dokumen dari ekstensi nama file; null = tak bisa di-preview, tetap unduh. */
export function docPreviewKind(name) {
    const parts = (name || '').split('.');
    if (parts.length < 2) return null;
    return DOC_KINDS[parts.pop().toLowerCase()] ?? null;
}

/** Ukuran byte manusiawi: B / KB / MB (1 desimal). */
export function fmtSize(n) {
    if (n == null) return '';
    if (n < 1024) return `${n} B`;
    if (n < 1048576) return `${(n / 1024).toFixed(1)} KB`;
    return `${(n / 1048576).toFixed(1)} MB`;
}

/**
 * Kemampuan media call di environment ini. `getUserMedia`/`getDisplayMedia` HANYA ada di
 * secure context (HTTPS atau localhost/127.0.0.1). Di `http://IP:port` biasa,
 * `navigator.mediaDevices` === undefined → memanggilnya melempar. Guard ini dipakai supaya
 * tombol call di-disable + kasih alasan jelas, bukan gagal senyap saat diklik.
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
 * Alasan (string) kenapa call jenis `kind` TAK bisa dijalankan di sini, atau `''` kalau bisa.
 * @param {'voice'|'camera'|'screen'} kind
 */
export function callSupportReason(kind) {
    const s = mediaSupport();
    if (kind === 'screen') {
        if (!s.secure) return 'Berbagi layar butuh koneksi aman — buka lewat https:// atau http://localhost.';
        if (!s.displayMedia) return 'Browser ini tak mendukung berbagi layar.';
        return '';
    }
    if (!s.secure || !s.userMedia) return 'Panggilan butuh koneksi aman — buka lewat https:// atau http://localhost.';
    return '';
}

/**
 * Alasan kenapa REKAM pesan suara tak bisa di sini, atau `''` kalau bisa.
 *
 * Dipisah dari `callSupportReason` karena tombol mic memang TIDAK digerbang seperti tombol
 * call — ia tetap bisa ditekan, dan penanganannya ada di jalur galat. Jalur galat generik akan
 * selalu berkata "Akses mikrofon diblokir — izinkan di pengaturan browser", padahal di
 * `http://IP:port` sebabnya bukan izin melainkan konteks tak aman (`navigator.mediaDevices`
 * undefined, jadi pemanggilannya melempar TypeError yang tertangkap catch yang sama). Pesan
 * generik itu mengirim user mencari-cari izin yang tak pernah ditolak siapa pun.
 */
export function recordSupportReason() {
    const s = mediaSupport();
    if (!s.secure || !s.userMedia) {
        return 'Rekam pesan suara butuh koneksi aman — buka lewat https:// atau http://localhost.';
    }
    return '';
}

/** Pesan emoji-saja (≤8 char, semua pictographic) → render jumbo (spt iMessage/WA). */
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
