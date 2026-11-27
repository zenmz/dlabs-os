// Incoming-call notifications while the main DChat window is closed; an open window handles the offer itself.
import { get } from 'svelte/store';
import { isCallHandlerWindow } from '../lib/callWindow.js';

const OFFER_TTL_MS = 30000; // matches RING_TIMEOUT_MS in CallPanel.svelte

// The offer waits here for App.svelte to drain once the window opens.
let pending = null;

/** Takes (and clears) the pending call offer, or null if none or expired. */
export function takePendingCallOffer() {
    if (!pending) return null;
    const fresh = Date.now() - pending.at < OFFER_TTL_MS;
    const evt = pending.evt;
    pending = null;
    return fresh ? evt : null;
}

function dchatWindowOpen(ctx) {
    try { return get(ctx.windows.list).some((w) => isCallHandlerWindow(w, 'dchat')); } catch (_) { return false; }
}

/** @returns stop() */
export function startCallNotify(ctx) {
    return ctx.p2p.on('signal', (evt) => {
        const data = evt?.data || {};
        if (data.t === 'hangup' || data.t === 'reject' || data.t === 'answer') {
            ctx.notify.stopRingtone?.();
            return;
        }
        if (data.t !== 'offer' || dchatWindowOpen(ctx)) return;

        pending = { evt, at: Date.now() };

        if (ctx.notify.permission() !== 'granted') {
            // Without OS notifications the window itself must open so the Accept/Decline prompt shows.
            ctx.openWindow({ pluginSlug: 'dchat' });
            return;
        }
        const t = get(ctx.t);
        const kind = t(data.kind === 'screen' ? 'notify.call.kind.screen' : data.kind === 'voice' ? 'notify.call.kind.voice' : 'notify.call.kind.video');
        ctx.notify.send({
            transient: true,
            kind: 'call',
            priority: 'high',
            title: t('notify.call.title'),
            body: t('notify.call.body', { kind }),
            group_key: 'call',
            intent: { slug: 'dchat' },
            meta: { duration_ms: OFFER_TTL_MS },
        }).then(({ presented }) => {
            // Held by DND or banners off: the call must still be answerable, unless the user switched DChat calls off.
            if (presented && !presented.off && !presented.toast && !presented.os) ctx.openWindow({ pluginSlug: 'dchat' });
        });
    });
}
