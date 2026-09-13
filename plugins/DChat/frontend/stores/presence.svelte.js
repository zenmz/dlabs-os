// stores/presence.svelte.js — konektivitas & auto-connect (runes). Mirror store kernel
// (svc.connectedPeers / svc.pinnedLinks) + preferensi pin lokal daemon.
//   onlinePeers        : Set<endpoint_id> gossip-neighbor aktif (connected)
//   pinLinks           : Map<endpoint_id,{connected,path}> status keep-alive auto-connect
//   onlinePeersByTopic : Map<topic, Set<endpoint_id>> reachability topic-spesifik
//   autoConnectIds     : Set<endpoint_id> ditandai auto-connect (pin) — preferensi LOKAL daemon
// CATATAN: "auto-connect pin" (keep-alive kernel, dipertahankan) BEDA dari "favorit" legacy
// (flag urutan percakapan lokal, DIBUANG di v2).
// deps: { svc, toast, hub } — hub.identity.myId dipakai guard self-pin.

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

    // Event 'presence' topic-spesifik → update reachability per-topic (dipakai status pesan grup).
    function onPresence(evt) {
        if (evt.topic) {
            const perTopic = new Set(onlinePeersByTopic.get(evt.topic) || []);
            if (evt.online) perTopic.add(evt.peer); else perTopic.delete(evt.peer);
            const next = new Map(onlinePeersByTopic);
            next.set(evt.topic, perTopic);
            onlinePeersByTopic = next;
        }
    }
    // Reachability topic-spesifik — fallback ke onlinePeers flat kalau topic ini belum pernah
    // muncul di event 'presence' sama sekali (mis. baru boot).
    function isPeerConnectedInTopic(topic, peer) {
        const perTopic = onlinePeersByTopic.get(topic);
        return perTopic ? perTopic.has(peer) : onlinePeers.has(peer);
    }

    // Prasyarat KIRIM, bukan prasyarat koneksi: daemon menolak `send_mailbox` ke penerima
    // yang `enc_pubkey`-nya belum ada di direktori (mailbox.rs — ECDH butuh kunci lawan).
    // Selama itu belum ter-sync, pesan pasti tertahan APA PUN kata angka presence.
    function hasSendKey(id) {
        const c = hub.contacts?.contacts?.find((x) => x.endpoint_id === id);
        // Kontak belum ada di direktori sama sekali (placeholder pesan-masuk) → jangan
        // menuduh; hanya entri direktori nyata tanpa enc_pubkey yang dinyatakan belum siap.
        return !c || !!c.enc_pubkey;
    }

    // Status kontak utk UI — dibaca reaktif di template. Urutan sengaja: prasyarat kirim
    // diperiksa DULUAN, karena "tersambung tapi tak bisa kirim" adalah keadaan yang paling
    // sering bikin user salah paham (pesan diam di 'queued' sementara header bilang aman).
    //  'no_key'    → identitas kunci peer belum sinkron → KIRIM MUSTAHIL, seberapa pun "online"
    //  'auto_live' → auto-connect & koneksi keep-alive HIDUP (bukti pong nyata)
    //  'connected' → terlihat sbg gossip-neighbor (TURUNAN NeighborUp/Down — bisa basi/bohong
    //                dua arah, jadi klaimnya sengaja lebih lemah dari auto_live)
    //  'auto_idle' → ditandai auto-connect tapi koneksi belum hidup ("menyambung…")
    //  'offline'   → tak ada sinyal koneksi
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
        } catch (_) { /* daemon belum siap — dicoba lagi lain kesempatan */ }
    }
    function isAutoConnected(id) { return autoConnectIds.has(id); }
    // "Sidebar = auto-connect": tahan koneksi kontak known hidup (daemon spawn_pin_keepalive).
    // Best-effort & idempoten — skip kalau sudah pinned.
    async function pinContact(id) {
        if (!id || id === myId() || autoConnectIds.has(id)) return;
        try { await svc.pins.set(id, true); await refreshPins(); } catch (_) { /* daemon belum siap */ }
    }
    // Rekonsiliasi boot: pin semua kontak known yang belum ter-pin. Background.
    async function ensureKnownPinned(knownIds) {
        await refreshPins();
        for (const id of knownIds) {
            if (id && id !== myId() && !autoConnectIds.has(id)) {
                try { await svc.pins.set(id, true); } catch (_) { /* lanjut sisanya */ }
            }
        }
        await refreshPins();
    }
    async function toggleAutoConnect(id) {
        try {
            await svc.pins.set(id, !isAutoConnected(id));
            await refreshPins();
        } catch (_) {
            emitToast({ message: 'Gagal mengubah auto-connect', variant: 'danger' });
        }
    }
    async function unpin(id) {
        try { await svc.pins.set(id, false); await refreshPins(); } catch (_) { /* jgn biarkan nyangkut */ }
    }

    return {
        get onlinePeers() { return onlinePeers; },
        get pinLinks() { return pinLinks; },
        get autoConnectIds() { return autoConnectIds; },
        boot, stop, onPresence, isPeerConnectedInTopic, contactStatus, hasSendKey,
        refreshPins, isAutoConnected, pinContact, ensureKnownPinned, toggleAutoConnect, unpin,
    };
}
