// Cross-shell notifier for incoming DProject notifications, active while the tab lives regardless of DProject windows.
// Pure presentation: shows the sender-built `title`/`body` from the 'dproject' mailbox app; no domain rules here.
// Dual-carry: the direct WS is the fast path; reliability comes from the server-side `DProjectMailboxListener`
// storing notices in `dproject_notices`, which are re-drained on boot, tab visible, and SSE reconnect.
import p2p from '../p2p/client.js';
import { toast } from './toastStore.js';
import { tSync } from '../lib/i18n/index.js';

const API_BASE = '/api/plugins/dproject';

let permission = typeof Notification !== 'undefined' ? Notification.permission : 'denied';
let started = false;
let draining = false;

/** @returns {boolean} whether it was actually displayed (and may be acked). */
function present(id, { title, body, from } = {}) {
    if (!title) return false;

    const line = [body, from && tSync('p2pDProjectNotify.from', { from })].filter(Boolean).join(' — ');

    if (document.hidden) {
        if (permission !== 'granted' || typeof Notification === 'undefined') return false;
        try {
            // The tag includes the unique event `id` so two notifications arriving while hidden do not overwrite each other.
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

/** Idempotent ack: an already-acked mailbox_id still returns 200 (see NoticeController::destroy). */
function ackNotice(mailboxId) {
    fetch(`${API_BASE}/p2p/notices/${encodeURIComponent(mailboxId)}`, { method: 'DELETE' }).catch(() => {});
}

async function drainPersistedNotices() {
    if (draining) return; // avoid overlapping fetches from the 3 triggers
    draining = true;
    try {
        const notices = await (await fetch(`${API_BASE}/p2p/notices`)).json();
        for (const n of notices || []) {
            const shown = present(n.mailbox_id, { title: n.title, body: n.body, from: n.from_nickname });
            // Not acked when display fails (e.g. hidden tab without permission); the row stays on the server for the next trigger.
            if (shown) ackNotice(n.mailbox_id);
        }
    } catch (_) {
        // Daemon/Laravel not ready; retried on the next trigger (visibility/reconnect).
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
            if (p === 'granted') drainPersistedNotices(); // was blocked on permission, retry
        }).catch(() => {});
    }

    drainPersistedNotices();

    document.addEventListener('visibilitychange', () => {
        if (!document.hidden) drainPersistedNotices();
    });

    // SSE reconnects (sleep/wake, daemon restart) do not replay; notices stored during the gap are only recoverable via drain.
    p2p.status.subscribe((s) => {
        if (s.online) drainPersistedNotices();
    });

    p2p.mailbox('dproject').on((e) => {
        const shown = present(e.id, e.payload && typeof e.payload === 'object' ? e.payload : {});
        if (!shown) return;
        // Unknown frame kinds produce no title, so they are neither shown nor acked here; the server listener decides.
        //
        // Shown via the direct path: ack on the server too so the next boot does not show it as unseen. The WS path can beat
        // `p2p:listen` (a separate process) writing the notice row, making the first ack a no-op; the delayed second ack closes that gap.
        ackNotice(e.id);
        setTimeout(() => ackNotice(e.id), 15000);
    });
}
