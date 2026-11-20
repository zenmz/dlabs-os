// Cross-shell incoming-call notifier, active while the workspace tab lives regardless of the DChat window.
// If the DChat window is open the plugin handles the offer; otherwise show an OS Notification and keep the offer pending for App.svelte to drain (takePendingCallOffer).
// ICE arriving before the window mounts may be missed.
import { get } from 'svelte/store';
import p2p from '../p2p/client.js';
import { warn } from '../lib/log.js';
import { tSync } from '../lib/i18n/index.js';
import { isCallHandlerWindow } from '../lib/callWindow.js';
import { windows, openWindow } from './windowStore.js';

const DCHAT_SLUG = 'dchat';
const OFFER_TTL_MS = 30000; // matches RING_TIMEOUT_MS in CallPanel.svelte

let permission = typeof Notification !== 'undefined' ? Notification.permission : 'denied';
let started = false;

// Offer waiting for App.svelte to drain when the DChat window opens from the notification.
let pending = null; // { evt: {from, data}, at: epochMs }

/** Whether the main DChat window exists (open/minimized = plugin still mounted and handles it). */
function dchatWindowOpen() {
    try { return get(windows).some((w) => isCallHandlerWindow(w, DCHAT_SLUG)); } catch (_) { return false; }
}

/** Takes (and clears) the pending call offer, or null if none/expired. */
export function takePendingCallOffer() {
    if (!pending) return null;
    const fresh = Date.now() - pending.at < OFFER_TTL_MS;
    const evt = pending.evt;
    pending = null;
    return fresh ? evt : null;
}

export function initP2pCallNotify() {
    if (started) return;
    started = true;

    if (typeof Notification !== 'undefined' && permission === 'default') {
        Notification.requestPermission().then((p) => { permission = p; }).catch(() => {});
    }

    p2p.on('signal', (evt) => {
        const data = evt?.data || {};
        if (data.t !== 'offer') return; // only offers mean "incoming call"
        if (dchatWindowOpen()) return; // window exists: the plugin's onCallSignal handles it

        pending = { evt, at: Date.now() }; // keep so App can drain it when opened

        if (typeof Notification === 'undefined' || permission !== 'granted') {
            // Without OS notification permission, still open the window so the Accept/Decline prompt shows.
            try { openWindow({ pluginSlug: DCHAT_SLUG }); } catch (e) { warn('p2pCallNotify', 'failed to open DChat window for incoming offer', e); }
            return;
        }
        try {
            const kindLabel = tSync(data.kind === 'screen' ? 'p2pCallNotify.kind.screen' : data.kind === 'voice' ? 'p2pCallNotify.kind.voice' : 'p2pCallNotify.kind.video');
            const n = new Notification(tSync('p2pCallNotify.title'), {
                body: tSync('p2pCallNotify.body', { kind: kindLabel }),
                tag: 'dchat-call',
            });
            n.onclick = () => {
                window.focus();
                try { openWindow({ pluginSlug: DCHAT_SLUG }); } catch (e) { warn('p2pCallNotify', 'failed to open DChat window from notification click', e); }
                n.close();
            };
        } catch (_) { /* fallback: open the window anyway */ try { openWindow({ pluginSlug: DCHAT_SLUG }); } catch (__) {} }
    });
}
