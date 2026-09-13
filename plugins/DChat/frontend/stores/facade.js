// stores/facade.js — FACADE domain tipis `chat` di atas store terdekomposisi. NOL logika:
// hanya delegasi getter/method reaktif ke identity/contacts/presence/groups/conversations.
// Tujuan: komponen cukup tahu satu antarmuka domain stabil (`chat.*`), tak peduli batas
// internal store. Getter memakai accessor supaya reaktivitas runes mengalir ke template.

export function createChatFacade(hub) {
    return {
        // — identitas —
        get myId() { return hub.identity.myId; },
        get nickname() { return hub.identity.nickname; },
        // — kontak / nama / presence —
        get contacts() { return hub.contacts.contacts; },
        get onlinePeers() { return hub.presence.onlinePeers; },
        senderName: (id) => hub.contacts.senderName(id),
        contactStatus: (id) => hub.presence.contactStatus(id),
        // — grup —
        get groups() { return hub.groups.groups; },
        // — daftar & thread —
        get convMeta() { return hub.conversations.convMeta; },
        get convFlags() { return hub.conversations.convFlags; },
        get convList() { return hub.conversations.convList; },
        get selectedId() { return hub.conversations.selectedId; },
        get selected() { return hub.conversations.selected; },
        get messages() { return hub.conversations.messages; },
        filterConversations: (...a) => hub.conversations.filterConversations(...a),
        tabCounts: () => hub.conversations.tabCounts(),
        threadRows: (...a) => hub.conversations.threadRows(...a),
        mentionCandidatesFor: (q) => hub.conversations.mentionCandidatesFor(q),
        reactionChips: (m) => hub.conversations.reactionChips(m),
        readerRows: (m) => hub.conversations.readerRows(m),
        resolveQuote: (r, d) => hub.conversations.resolveQuote(r, d),
        mediaSrc: (f) => hub.conversations.mediaSrc(f),
        blobStatus: (f) => hub.conversations.blobStatus(f),
        ensureBlob: (m) => hub.conversations.ensureBlob(m),
        retryBlob: (m) => hub.conversations.retryBlob(m),
        toggleReaction: (m, e) => hub.conversations.toggleReaction(m, e),
        retry: (m) => hub.conversations.retry(m),
        // Dipakai wadah kartu (CardSlot/ThreadActions) untuk menyerahkan `ctx.cards.send`
        // ke paket penyumbang — ia mengirim kartunya sebagai pesan biasa.
        sendCard: (peer, card) => hub.conversations.sendCard(peer, card),
    };
}
