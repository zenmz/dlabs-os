// Contact directory + "active" (known) contacts + 1:1 topic derivation.
//   contacts        : the daemon's whole ContactStore (can be large; the sidebar renders only known)
//   knownContactIds : contacts ever chatted with (localStorage per identity)
//   topicByContact  : endpoint_id → 1:1 topic (sha256 of the sorted pair)

import { shortId } from '../lib/format.js';

export function createContactsStore({ svc, toast, hub, t: tr = (key) => key }) {
    const emitToast = (m) => toast?.(m);
    const myId = () => hub.identity.myId;

    let contacts = $state([]);
    let knownContactIds = $state(new Set());
    let topicByContact = $state({});

    // Endpoint ids that arrived via an INCOMING message but are not yet in the daemon directory (contact-sync pending); refreshContacts keeps these placeholders so a freshly surfaced conversation does not flicker away. Non-reactive.
    const inboundPlaceholders = new Set();

    function loadKnownFromStorage({ persist = true } = {}) {
        const id = myId();
        const raw = localStorage.getItem('dchatv2.known.' + id);
        if (raw != null) {
            try { return new Set(JSON.parse(raw) || []); } catch (_) { return new Set(); }
        }
        // Seed once from the old `dchat.known.*` key; read only, never written back.
        const legacy = localStorage.getItem('dchat.known.' + id);
        if (legacy != null) {
            try { const s = new Set(JSON.parse(legacy) || []); if (persist) saveKnown(s); return s; } catch (_) {}
        }
        return null; // never saved before
    }
    function saveKnown(set = knownContactIds) {
        const id = myId();
        if (!id) return; // myId null (daemon unreachable) → do not persist under key '…null'
        try { localStorage.setItem('dchatv2.known.' + id, JSON.stringify([...set])); } catch (_) {}
    }
    function markKnown(endpointId) {
        if (knownContactIds.has(endpointId)) return;
        knownContactIds = new Set(knownContactIds).add(endpointId);
        saveKnown();
    }

    async function boot() {
        try { localStorage.removeItem('dchatv2.known.null'); } catch (_) {}
        await refreshContacts();
        const known = loadKnownFromStorage();
        // NOT seeded from `contacts` (ContactStore): that is a discovered directory, not conversation history. Fresh starts empty; existing 1:1 conversations surface via surfaceOfflineDocs.
        knownContactIds = known ?? new Set();
        if (known == null) saveKnown();
        hub.presence.ensureKnownPinned(knownContactIds);
    }
    // Share window: read the directory and known list only; storage and pins stay the main window's.
    async function bootReadOnly() {
        await refreshContacts();
        try { knownContactIds = loadKnownFromStorage({ persist: false }) ?? new Set(); } catch (_) { knownContactIds = new Set(); }
    }

    async function refreshContacts() {
        let list = [];
        try { list = await svc.contacts.list(); } catch (_) { list = []; }
        // Display name: local override wins, then broadcast nickname, then endpoint_id.
        list = list.map((c) => ({ ...c, name: c.local_name || c.nickname || shortId(c.endpoint_id) }));
        // The ContactStore always has a record for self; do not show it.
        contacts = list.filter((c) => c.endpoint_id !== myId());
        // Keep incoming-message placeholders missing from the directory.
        for (const id of inboundPlaceholders) {
            if (id === myId() || contacts.some((c) => c.endpoint_id === id)) {
                inboundPlaceholders.delete(id);
            } else {
                contacts = [...contacts, { endpoint_id: id, name: shortId(id) }];
            }
        }
        contacts = byName(contacts);
        if (myId()) {
            const next = { ...topicByContact };
            for (const c of list) {
                if (next[c.endpoint_id]) continue;
                next[c.endpoint_id] = await svc.topicFor(myId(), c.endpoint_id);
            }
            topicByContact = next;
        }
    }

    // Sorted here rather than trusting the source: `/contacts` sorts by name, `/contacts/search` by endpoint_id, and placeholders are appended at the tail.
    function byName(list) {
        return [...list].sort((a, b) =>
            (a.name || a.endpoint_id).localeCompare(b.name || b.endpoint_id, undefined, { sensitivity: 'base' }),
        );
    }

    async function addContact(id, trusted, qrNonce) {
        await svc.contacts.add(id, trusted, qrNonce); // throws → dialog shows the error
        await refreshContacts();
        markKnown(id); // explicit user action → appears in the sidebar at once
        hub.conversations.joinAllKnown(); // subscribe to its topic now
        hub.presence.pinContact(id); // sidebar = auto-connect
    }

    // Open/start a 1:1 conversation with a contact already in the directory but never chatted with.
    async function startDirect(endpointId) {
        if (!endpointId || endpointId === myId()) return null;
        if (!myId()) {
            emitToast({ message: tr('store.identityNotReady'), variant: 'danger' });
            return null;
        }
        markKnown(endpointId);
        if (!topicByContact[endpointId]) {
            topicByContact = { ...topicByContact, [endpointId]: await svc.topicFor(myId(), endpointId) };
        }
        await hub.conversations.joinAllKnown();
        hub.presence.pinContact(endpointId);
        return hub.conversations.convList.find((c) => c.cid === endpointId) || null;
    }

    // Ensure the 1:1 conversation is surfaced when the peer messages first (idempotent). Positive check: `topic` MUST be the 1:1 topic with `author` (symmetric sorted-pair topicFor), not a group topic. Async because topicFor is async when the sender is not in the directory.
    async function ensureInboundSurfaced(topic, author) {
        if (!author || author === myId() || !myId() || knownContactIds.has(author)) return;
        const expected = topicByContact[author] || (await svc.topicFor(myId(), author));
        if (topic !== expected) return; // not the 1:1 topic with author → do not surface
        if (knownContactIds.has(author)) return; // may change during the await
        markKnown(author);
        if (!topicByContact[author]) topicByContact = { ...topicByContact, [author]: expected };
        if (!contacts.some((c) => c.endpoint_id === author)) {
            inboundPlaceholders.add(author);
            contacts = byName([...contacts, { endpoint_id: author, name: shortId(author) }]);
            refreshContacts();
        }
        hub.presence.pinContact(author); // consistent with startDirect/addContact
    }

    // Local name override (local_name) for one contact, on our side only; empty → remove.
    async function renameContact(endpointId, localName) {
        try {
            await svc.contacts.setLocalName(endpointId, (localName || '').trim() || null);
            await refreshContacts();
        } catch (_) {
            emitToast({ message: tr('store.renameContactFailed'), variant: 'danger' });
        }
    }

    async function removeContact(conv) {
        await svc.contacts.remove(conv.cid); // throws → toast in the caller
        hub.presence.unpin(conv.cid);
        const t = topicByContact[conv.cid];
        // Order matters: forget the doc BEFORE dropping topicByContact, while the topic is still known; otherwise the contact vanishes from the sidebar but the doc stays and the next reload rebuilds the conversation from the doc list as a bare endpoint_id hex.
        // Failure deliberately does NOT throw (the contact is already deleted, so aborting would leave a confusing half state) but must not be swallowed either: the dialog promised the history goes too, so the user must know.
        if (t) {
            try { await svc.forgetDoc(t); }
            catch (_) {
                emitToast({ message: tr('store.contactRemovedHistoryFailed'), variant: 'warn' });
            }
        }
        if (t) { const nx = { ...topicByContact }; delete nx[conv.cid]; topicByContact = nx; }
        // Also remove from known (conversation leaves the sidebar).
        if (knownContactIds.has(conv.cid)) {
            const nk = new Set(knownContactIds); nk.delete(conv.cid); knownContactIds = nk; saveKnown();
        }
        await refreshContacts();
    }

    // Sender name resolution (shared across stores/components).
    function senderName(id) {
        if (id === myId()) return tr('store.you');
        const c = contacts.find((x) => x.endpoint_id === id);
        return c?.name || shortId(id);
    }

    return {
        get contacts() { return contacts; },
        get knownContactIds() { return knownContactIds; },
        get topicByContact() { return topicByContact; },
        boot, bootReadOnly, refreshContacts, addContact, startDirect, ensureInboundSurfaced,
        renameContact, removeContact, markKnown, senderName,
    };
}
