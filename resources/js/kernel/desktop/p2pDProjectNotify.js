// Notifier lintas-shell untuk notifikasi DProject masuk — AKTIF selama tab hidup, LEPAS
// dari window DProject terbuka atau tidak (sama pola `p2pNotify.js`/`p2pCallNotify.js`).
// Murni presentasi: dengar `mailbox` app 'dproject', tampilkan `title`/`body` yang datang
// JADI dari pengirim. Kalimatnya sengaja TIDAK dirakit di sini — dengan lima jenis
// peristiwa (assignment, tenggat, jadwal bergeser, komentar, revisi rencana) merakit di
// penerima berarti memindahkan lima aturan domain ke kernel desktop yang justru harus
// tetap buta domain.
// Tak ada deep-link "buka task" — task itu milik project di MESIN PENGIRIM, tak ada
// record lokal yang bisa dibuka di penerima.
//
// Dual-carry (pola sama DChat, lihat komentar p2pNotify.js): WS langsung ke daemon di sini
// cuma jalur CEPAT saat tab kebetulan terbuka. Keandalan sesungguhnya ada di
// `DProjectMailboxListener` (server-side, selalu hidup via `p2p:listen`) yang
// menyimpan tiap notifikasi ke `dproject_notices` — tanpa itu, `p2p:listen`
// akan menguras+ACK inbox daemon sebelum tab sempat dibuka, dan notifikasinya hilang
// permanen. Notice tersimpan ditarik ulang di sini pada tiga titik: boot, tab jadi
// terlihat lagi, dan SSE p2p reconnect — bukan cuma sekali saat boot, supaya notifikasi
// yang tiba selagi tab tersembunyi TANPA izin OS Notification (jadi tak bisa ditampilkan
// seketika) tetap sempat tampil begitu ada kesempatan, bukan diam-diam ter-ack tanpa
// pernah dilihat.
import p2p from '../p2p/client.js';
import { toast } from './toastStore.js';

const API_BASE = '/api/plugins/dproject';

let permission = typeof Notification !== 'undefined' ? Notification.permission : 'denied';
let started = false;
let draining = false;

/** @returns {boolean} benar-benar tertampil (jadi boleh di-ack) atau tidak. */
function present(id, { title, body, from } = {}) {
    if (!title) return false;

    const line = [body, from && `dari ${from}`].filter(Boolean).join(' — ');

    if (document.hidden) {
        if (permission !== 'granted' || typeof Notification === 'undefined') return false;
        try {
            // Tag menyertakan `id` (unik per event, lihat kontrak mailbox) — tanpa itu
            // dua notifikasi berbeda yang tiba saat tab tersembunyi saling menimpa dan
            // yang pertama tak pernah terlihat (tak ada record lokal utk memulihkannya).
            const n = new Notification(`DProject — ${title}`, { body: line, tag: `dproject-${id}` });
            n.onclick = () => { window.focus(); n.close(); };
        } catch (_) {
            return false;
        }
        return true;
    }

    toast({ title, message: line, variant: 'info' });
    return true;
}

/** Ack idempoten: mailbox_id yang sudah tak ada di server (mis. sudah di-ack jalur
 *  lain) tetap 200 — lihat NoticeController::destroy. */
function ackNotice(mailboxId) {
    fetch(`${API_BASE}/p2p/notices/${encodeURIComponent(mailboxId)}`, { method: 'DELETE' }).catch(() => {});
}

async function drainPersistedNotices() {
    if (draining) return; // dipanggil dari 3 pemicu berbeda — hindari fetch tumpang tindih
    draining = true;
    try {
        const notices = await (await fetch(`${API_BASE}/p2p/notices`)).json();
        for (const n of notices || []) {
            const shown = present(n.mailbox_id, { title: n.title, body: n.body, from: n.from_nickname });
            // TIDAK di-ack kalau gagal tampil (mis. tab hidden & izin Notification belum
            // granted) — baris tetap di server, dicoba lagi pemicu berikutnya. Meng-ack
            // tanpa syarat di sini persis mereproduksi bug asli (hilang tanpa pernah dilihat).
            if (shown) ackNotice(n.mailbox_id);
        }
    } catch (_) {
        // Daemon/Laravel belum siap — dicoba lagi pemicu berikutnya (visibility/reconnect).
    } finally {
        draining = false;
    }
}

export function initP2pDProjectNotify() {
    if (started) return;
    started = true;

    if (typeof Notification !== 'undefined' && permission === 'default') {
        Notification.requestPermission().then((p) => {
            permission = p;
            if (p === 'granted') drainPersistedNotices(); // tadi tertahan krn izin, coba lagi
        }).catch(() => {});
    }

    drainPersistedNotices();

    document.addEventListener('visibilitychange', () => {
        if (!document.hidden) drainPersistedNotices();
    });

    // SSE p2p putus-nyambung (sleep/wake, restart daemon) tak me-replay — notice yang
    // tersimpan server-side selama gap itu cuma bisa ditarik lewat drain, bukan lewat
    // event live yang sudah lewat.
    p2p.status.subscribe((s) => {
        if (s.online) drainPersistedNotices();
    });

    p2p.mailbox('dproject').on((e) => {
        const shown = present(e.id, e.payload && typeof e.payload === 'object' ? e.payload : {});
        if (!shown) return;
        // Frame berjenis asing tak menghasilkan title, jadi tak tertampil dan tak
        // ter-ack di sini — biar listener server yang memutuskan menyimpannya atau
        // tidak.
        //
        // Sudah ditampilkan lewat jalur langsung — ack juga di server supaya boot
        // berikutnya tak menampilkannya lagi sbg "belum dilihat". Jalur ini (WS
        // langsung ke daemon) bisa lebih cepat dari `p2p:listen` (proses TERPISAH,
        // via SSE) yang baru menulis baris notice-nya — ack pertama lalu jadi no-op
        // (baris belum ada), dan tulisan yang menyusul jadi "hantu" tak ter-ack.
        // Ack kedua sesudah jeda menutup celah itu tanpa perlu tombstone.
        ackNotice(e.id);
        setTimeout(() => ackNotice(e.id), 15000);
    });
}
