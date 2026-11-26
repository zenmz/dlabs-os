// Thin `chat` domain facade over the decomposed stores, with ZERO logic: it only delegates reactive getters/methods so components know one stable domain interface. Getters use accessors so rune reactivity flows into templates.

export function createChatFacade(hub) {
    return {
        get myId() { return hub.identity.myId; },
        get nickname() { return hub.identity.nickname; },
        get contacts() { return hub.contacts.contacts; },
        get onlinePeers() { return hub.presence.onlinePeers; },
        senderName: (id) => hub.contacts.senderName(id),
        contactStatus: (id) => hub.presence.contactStatus(id),
        get groups() { return hub.groups.groups; },
        get convMeta() { return hub.conversations.convMeta; },
        get convFlags() { return hub.conversations.convFlags; },
        get convList() { return hub.conversations.convList; },
        get selectedId() { return hub.conversations.selectedId; },
        get selected() { return hub.conversations.selected; },
        get messages() { return hub.conversations.messages; },
        filterConversations: (...a) => hub.conversations.filterConversations(...a),
        searchMessages: (q) => hub.conversations.searchMessages(q),
        tabCounts: () => hub.conversations.tabCounts(),
        threadRows: (...a) => hub.conversations.threadRows(...a),
        mentionCandidatesFor: (q) => hub.conversations.mentionCandidatesFor(q),
        reactionChips: (m) => hub.conversations.reactionChips(m),
        messageInfo: (m) => hub.conversations.messageInfo(m),
        resolveQuote: (r, d) => hub.conversations.resolveQuote(r, d),
        mediaSrc: (f) => hub.conversations.mediaSrc(f),
        blobStatus: (f) => hub.conversations.blobStatus(f),
        ensureBlob: (m) => hub.conversations.ensureBlob(m),
        retryBlob: (m) => hub.conversations.retryBlob(m),
        toggleReaction: (m, e) => hub.conversations.toggleReaction(m, e),
        retry: (m) => hub.conversations.retry(m),
        // Package offer cards cross over the ordinary message path (lib/card.js).
        sendCard: (peer, card) => hub.conversations.sendCard(peer, card),
    };
}
