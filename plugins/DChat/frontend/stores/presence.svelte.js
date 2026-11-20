// Connectivity and auto-connect (runes). Mirrors the kernel stores (svc.connectedPeers / svc.pinnedLinks) + the daemon's local pin preference.
//   onlinePeers        : Set<endpoint_id> active gossip neighbors (connected)
//   pinLinks           : Map<endpoint_id,{connected,path}> auto-connect keep-alive status
//   onlinePeersByTopic : Map<topic, Set<endpoint_id>> topic-specific reachability
//   autoConnectIds     : Set<endpoint_id> marked auto-connect (pin), a LOCAL daemon preference
// "auto-connect pin" (kernel keep-alive) is distinct from the legacy "favorite" (local conversation-order flag, removed in v2).

import { tSync } from '@dlabsos/i18n';

const tr = (key, params) => tSync(key, params, 'dchat');

export function createPresenceStore({ svc, toast, hub }) {
    const emitToast = (m) => toast?.(m);
    const myId = () => hub.identity.myId;

    let onlinePeers = $state(new Set());
    let pinLinks = $state(new Map());
    let onlinePeersByTopic = $state(new Map());
    let autoConnectIds = $state(new Set());

    let connectedUnsub = null, pinLinksUnsub = null;

    function boot() {
        connectedUnsub = svc.connectedPeers.subscribe((set) => { onlinePeers = set; });
        pinLinksUnsub = svc.pinnedLinks.subscribe((m) => { pinLinks = m; });
        refreshPins();
    }
    function stop() {
        if (connectedUnsub) connectedUnsub();
        if (pinLinksUnsub) pinLinksUnsub();
    }

    // Topic-specific 'presence' event → per-topic reachability (used for group message status).
    function onPresence(evt) {
        if (evt.topic) {
            const perTopic = new Set(onlinePeersByTopic.get(evt.topic) || []);
            if (evt.online) perTopic.add(evt.peer); else perTopic.delete(evt.peer);
            const next = new Map(onlinePeersByTopic);
            next.set(evt.topic, perTopic);
            onlinePeersByTopic = next;
        }
    }
    // Topic-specific reachability; falls back to flat onlinePeers when this topic has never appeared in a 'presence' event (e.g. just booted).
    function isPeerConnectedInTopic(topic, peer) {
        const perTopic = onlinePeersByTopic.get(topic);
        return perTopic ? perTopic.has(peer) : onlinePeers.has(peer);
    }

    // A SEND precondition, not a connection one: the daemon rejects `send_mailbox` to a recipient whose `enc_pubkey` is not in the directory yet (mailbox.rs: ECDH needs the peer key), so the message is held no matter what presence says.
    function hasSendKey(id) {
        const c = hub.contacts?.contacts?.find((x) => x.endpoint_id === id);
        // Contact absent from the directory (incoming-message placeholder) → do not accuse; only real directory entries without enc_pubkey count as not ready.
        return !c || !!c.enc_pubkey;
    }

    // Contact status for the UI, read reactively in the template. The send precondition is checked FIRST because "connected but cannot send" confuses users most (message sits 'queued' while the header says all is well).
    // 'no_key'    → peer key identity not synced → SENDING IS IMPOSSIBLE however "online"
    // 'auto_live' → auto-connect and the keep-alive connection is ALIVE (real pong proof)
    // 'connected' → seen as gossip neighbor (derived from NeighborUp/Down, can be stale either way, so a weaker claim than auto_live)
    // 'auto_idle' → marked auto-connect but the connection is not alive yet ("connecting…")
    // 'offline'   → no connection signal
    function contactStatus(id) {
        if (!hasSendKey(id)) return 'no_key';
        if (pinLinks.get(id)?.connected) return 'auto_live';
        if (onlinePeers.has(id)) return 'connected';
        if (autoConnectIds.has(id)) return 'auto_idle';
        return 'offline';
    }

    async function refreshPins() {
        try {
            const { pinned } = await svc.pins.list();
            autoConnectIds = new Set(pinned);
        } catch (_) { /* daemon not ready, retried later */ }
    }
    function isAutoConnected(id) { return autoConnectIds.has(id); }
    // "Sidebar = auto-connect": keep known contacts' connections alive (daemon spawn_pin_keepalive). Best-effort and idempotent; skipped when already pinned.
    async function pinContact(id) {
        if (!id || id === myId() || autoConnectIds.has(id)) return;
        try { await svc.pins.set(id, true); await refreshPins(); } catch (_) { /* daemon not ready */ }
    }
    // Boot reconciliation: pin every known contact not yet pinned.
    async function ensureKnownPinned(knownIds) {
        await refreshPins();
        for (const id of knownIds) {
            if (id && id !== myId() && !autoConnectIds.has(id)) {
                try { await svc.pins.set(id, true); } catch (_) { /* continue with the rest */ }
            }
        }
        await refreshPins();
    }
    async function toggleAutoConnect(id) {
        try {
            await svc.pins.set(id, !isAutoConnected(id));
            await refreshPins();
        } catch (_) {
            emitToast({ message: tr('store.autoConnectFailed'), variant: 'danger' });
        }
    }
    async function unpin(id) {
        try { await svc.pins.set(id, false); await refreshPins(); } catch (_) { /* do not leave it stuck */ }
    }

    return {
        get onlinePeers() { return onlinePeers; },
        get pinLinks() { return pinLinks; },
        get autoConnectIds() { return autoConnectIds; },
        boot, stop, onPresence, isPeerConnectedInTopic, contactStatus, hasSendKey,
        refreshPins, isAutoConnected, pinContact, ensureKnownPinned, toggleAutoConnect, unpin,
    };
}
