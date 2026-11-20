// OS notifier for incoming DChat messages while the workspace tab lives, independent of the DChat window.
// Presentation only: delivery/persistence stay in `p2p:listen`; kernel stays domain-blind.
import p2p from '../p2p/client.js';

let permission = typeof Notification !== 'undefined' ? Notification.permission : 'denied';
let started = false;

export function initP2pNotify() {
    if (started || typeof Notification === 'undefined') return;
    started = true;

    // Ask permission once (best-effort; some browsers need a gesture)
    if (permission === 'default') {
        Notification.requestPermission().then((p) => { permission = p; }).catch(() => {});
    }

    p2p.mailbox('dchat').on((e) => {
        if (e.type !== 'msg') return;
        if (!document.hidden) return;          // focused tab: in-app UI handles it
        if (permission !== 'granted') return;
        const text = e.payload && typeof e.payload === 'object' ? e.payload.text : '';
        try {
            const n = new Notification('DChat', {
                body: String(text || 'Pesan baru').slice(0, 140),
                tag: 'dchat-message',
            });
            n.onclick = () => { window.focus(); n.close(); };
        } catch (_) { /* notification failure ignored */ }
    });
}
