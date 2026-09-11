// Notifier OS lintas-shell untuk pesan DChat masuk — AKTIF selama tab workspace hidup,
// LEPAS dari apakah window DChat sedang terbuka/fokus. Menutup sisi "notifikasi sampai"
// (WS-A): saat tab di-background, pengguna tetap ditepuk lewat Notification OS.
//
// Batas: modul presentasi murni. Keandalan/persistensi pesan TETAP di jalur lain —
// dual-carry mailbox + fold ke doc oleh `p2p:listen` (server-side, selalu hidup). Di sini
// cuma dengar event `mailbox` app 'dchat' (payload sudah didekripsi daemon) & tampilkan
// notifikasi bila tab tak terlihat. Tidak menyentuh semantik chat (kernel buta-domain).
import p2p from '../p2p/client.js';

let permission = typeof Notification !== 'undefined' ? Notification.permission : 'denied';
let started = false;

export function initP2pNotify() {
    if (started || typeof Notification === 'undefined') return;
    started = true;

    // Minta izin sekali (best-effort; sebagian browser butuh gesture — kalau ditolak,
    // diam saja, tak ada notifikasi OS tapi jalur pesan tetap jalan).
    if (permission === 'default') {
        Notification.requestPermission().then((p) => { permission = p; }).catch(() => {});
    }

    p2p.mailbox('dchat').on((e) => {
        if (e.type !== 'msg') return;
        if (!document.hidden) return;          // tab fokus → biarkan UI in-app yang urus
        if (permission !== 'granted') return;
        const text = e.payload && typeof e.payload === 'object' ? e.payload.text : '';
        try {
            const n = new Notification('DChat', {
                body: String(text || 'Pesan baru').slice(0, 140),
                tag: 'dchat-message',
            });
            n.onclick = () => { window.focus(); n.close(); };
        } catch (_) { /* abaikan kegagalan notifikasi */ }
    });
}
