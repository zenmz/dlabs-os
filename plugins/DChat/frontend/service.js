// The only seam between DChat and core P2P (`ctx.p2p`); stores and components use `svc`, not raw `ctx.p2p`.
//
// WIRE CONTRACT (do not change): mailbox app `dchat`, the doc key conventions (`msg:`/`react:`/`receipt:`/`del:`/`edit:`)
// and topic derivation are shared with other peers and the core offline fold (MailboxMessageFoldListener,
// `p2p:listen`). Message value formats (`{text,replyTo,origin}` / `{file,origin}`) must stay exact.

import { topicFor } from './lib/topic.js';
import { isLockedValue } from './lib/crypto.js';
import { delKey, deletedBy, parseDelKey } from './lib/deletion.js';
import { editKey, editedText, parseEditKey, withEdit } from './lib/edit.js';

export function createDchatService(p2p) {
    // Cached self identity, used to build `msg:/react:/receipt:` doc keys.
    let selfId = null;
    async function self() {
        if (!selfId) selfId = await p2p.identity();
        return selfId;
    }

    // Strictly increasing per-client timestamp (message identity in the doc key); bump +1 when two sends land in the same millisecond.
    let lastTs = 0;
    function nextTs() {
        const now = Date.now();
        lastTs = now > lastTs ? now : lastTs + 1;
        return lastTs;
    }

    // Local receipt guard: 'read' beats 'delivered', so 'delivered' is never written after 'read'.
    // Key = `${topic}:${msgAuthor}:${msgTs}`.
    const RECEIPT_RANK = { delivered: 1, read: 2 };
    const receiptSent = {};
    async function writeReceipt(topic, author, ts, kind) {
        const k = `${topic}:${author}:${ts}`;
        if ((RECEIPT_RANK[receiptSent[k]] ?? 0) >= RECEIPT_RANK[kind]) return;
        receiptSent[k] = kind;
        const id = await self();
        return p2p.doc(topic).put(`receipt:${id}:${author}:${ts}`, kind);
    }

    // Every doc write sends a full snapshot, so the 'delivered' receipts of a catch-up are written together.
    const DELIVERED_BATCH_MS = 50;
    const DELIVERED_BATCH_MAX = 100; // MAX_PUT_MANY in daemons/p2p/src/doc.rs
    const deliveredQueue = new Map(); // topic → { items: Map(`author:ts` → {author, ts}), done: Promise }
    async function flushDelivered(topic) {
        const id = await self();
        const { items } = deliveredQueue.get(topic);
        deliveredQueue.delete(topic);
        const entries = [];
        for (const { author, ts } of items.values()) {
            const k = `${topic}:${author}:${ts}`;
            if (receiptSent[k]) continue;
            receiptSent[k] = 'delivered';
            entries.push({ key: `receipt:${id}:${author}:${ts}`, value: 'delivered' });
        }
        for (let i = 0; i < entries.length; i += DELIVERED_BATCH_MAX) {
            await p2p.doc(topic).putMany(entries.slice(i, i + DELIVERED_BATCH_MAX));
        }
    }
    function queueDelivered(topic, author, ts) {
        let q = deliveredQueue.get(topic);
        if (!q) {
            q = { items: new Map() };
            q.done = new Promise((resolve) => setTimeout(resolve, DELIVERED_BATCH_MS)).then(() => flushDelivered(topic));
            deliveredQueue.set(topic, q);
        }
        q.items.set(`${author}:${ts}`, { author, ts });
        return q.done;
    }

    return {
        identity: () => p2p.identity(),
        status: p2p.status, // Svelte store (read via .subscribe)
        connectedPeers: p2p.connectedPeers, // Svelte store Set<endpoint_id>
        pinnedLinks: p2p.pinnedLinks, // Svelte store Map<endpoint_id,{connected,path}>
        on: (type, cb) => p2p.on(type, cb),

        // — conversations: chat on top of the kernel's generic, domain-blind `doc()` pipe.
        //   msg → {text,replyTo,origin,edited?}; react → emoji string; receipt → 'delivered'|'read'. —
        join: (topic, members) => p2p.doc(topic).join(members),
        // Register the topic encryption key; 1:1: {peer} (ECDH), group: {keyHex}.
        setDocKey: (topic, opts) => p2p.doc(topic).setKey(opts),
        // msg:{selfId}:{ts} = {text, replyTo, origin}. With `peer` (1:1) the message is also stashed in the mailbox
        // so it arrives even if the recipient is offline; the recipient folds into the same key (idempotent).
        // Groups (no `peer`) use `sendGroupCopy`.
        send: async (topic, text, replyTo, peer) => {
            const id = await self();
            const ts = nextTs();
            const replyMeta = replyTo ? { author: replyTo.author, ts: replyTo.ts } : null;
            await p2p.doc(topic).put(`msg:${id}:${ts}`, { text, replyTo: replyMeta, origin: 'human' });
            if (peer) {
                p2p.mailbox('dchat')
                    .send(peer, 'msg', `${id}:${ts}`, { topic, author: id, ts, text, replyTo: replyMeta })
                    .catch(() => { /* the doc/gossip path still runs; the status rises from the ACK */ });
            }
            return { author: id, ts };
        },
        // Record a file/voice message in the CRDT doc: metadata and content-addressed id only (bytes go via
        // sendFile). Also stashed in the mailbox so it arrives even if the recipient is offline.
        sendFileMessage: async (topic, file, peer) => {
            const id = await self();
            const ts = nextTs();
            await p2p.doc(topic).put(`msg:${id}:${ts}`, { file, origin: 'human' });
            if (peer) {
                p2p.mailbox('dchat').send(peer, 'msg', `${id}:${ts}`, { topic, author: id, ts, file })
                    .catch(() => {});
            }
            return { author: id, ts };
        },
        // Group copy for members who may be offline; folded by the receiver's server, never by its browser.
        sendGroupCopy: (peers, payload) => {
            for (const peer of peers) {
                p2p.mailbox('dchat').send(peer, 'gmsg', `${payload.author}:${payload.ts}`, payload).catch(() => {});
            }
        },
        // Group system message: readable `text` + structured `sys` (see lib/groupsys.js).
        sendSystem: async (topic, text, sys) => {
            const id = await self();
            const ts = nextTs();
            await p2p.doc(topic).put(`msg:${id}:${ts}`, { text, sys, origin: 'human' });
            return { author: id, ts };
        },
        // Fold a mailbox message into the local doc under the same `msg:{author}:{ts}` key as the gossip path
        // (idempotent), then through the normal onChange pipeline. @returns unsubscribe().
        onMailboxMsg: (cb) =>
            p2p.mailbox('dchat').on((e) => {
                if (e.type !== 'msg') return;
                const p = e.payload || {};
                if (p.topic && p.author && p.ts != null) {
                    const val = p.file
                        ? { file: p.file, origin: 'human' }
                        : { text: p.text, replyTo: p.replyTo || null, origin: 'human' };
                    p2p.doc(p.topic).put(`msg:${p.author}:${p.ts}`, val).catch(() => {});
                }
                cb?.(e);
            }),
        // Edit OWN message: readers trust `edit:`; `msg:` is overwritten too so older peers see the edit.
        editMessage: async (topic, ts, text) => {
            const id = await self();
            const key = `msg:${id}:${ts}`;
            const existing = (await p2p.doc(topic).get(key)) || {};
            return p2p.doc(topic).putMany([
                { key: editKey(id, ts), value: { text, at: Date.now() } },
                { key, value: { ...existing, text, edited: true } },
            ]);
        },
        // Only the author overwrites `msg:`; an admin's deletion lives in the `del:` key alone.
        deleteMessage: async (topic, author, ts) => {
            const id = await self();
            await p2p.doc(topic).put(delKey(author, ts), { by: id });
            if (author === id) await p2p.doc(topic).put(`msg:${id}:${ts}`, { deleted: true, origin: 'human' });
        },
        // react:{msgAuthor}:{msgTs}:{selfReactor} = emoji; 'remove' deletes the key.
        react: async (topic, msgAuthor, msgTs, emoji, op = 'add') => {
            const id = await self();
            const key = `react:${msgAuthor}:${msgTs}:${id}`;
            if (op === 'remove') return p2p.doc(topic).del(key);
            return p2p.doc(topic).put(key, emoji);
        },
        // receipt:{selfId}:{author}:{ts} = 'read'; 'read' wins over 'delivered'.
        markRead: (topic, author, ts) => writeReceipt(topic, author, ts, 'read'),
        markDelivered: (topic, author, ts) => queueDelivered(topic, author, ts),
        crdtHistory: (topic) => crdtHistory(p2p, topic, self),
        // Enumerate topic docs that have entries (domain-blind). @returns [{topic, count}].
        listDocs: () => p2p.listDocs(),
        // Forget a whole conversation's history on this device (delete doc + drop subscription). Local only.
        // The daemon answers HTTP 200 with `ok:false` + `galat` when the file fails to delete (the
        // subscription is still dropped); `daemonPost` only throws on non-2xx, so `ok` is checked here.
        forgetDoc: async (topic) => {
            const r = await p2p.doc(topic).forget();
            if (r && r.ok === false) throw new Error(r.galat || 'failed to delete conversation history');
            return r;
        },

        // Subscribe to doc changes of ALL topics (routed by topic in the store). value is JSON.parse'd; value=null ⇒ key deleted. cb({topic, key, value}).
        onChange: (cb) =>
            p2p.on('change', (e) => {
                let value = e.value;
                if (value != null) { try { value = JSON.parse(value); } catch (_) { /* raw */ } }
                cb({ topic: e.topic, key: e.key, value: value ?? null });
            }),

        contacts: p2p.contacts,
        pins: p2p.pins,
        trust: p2p.trust,

        getConfig: () => p2p.config.get(),
        setNickname: async (nickname) => {
            const current = await p2p.config.get();
            return p2p.config.set({ relay_url: current.relay_url, presence_url: current.presence_url, nickname });
        },

        // HUMAN to AI proxy path (assistant replies to contacts); DChat domain, served by
        // the Laravel control plane rather than the P2P kernel.
        getDelegateConfig: () => laravelP2p('/delegate-config'),
        // `changes`: {mode}, {about} and/or {progress}; the timezone lets the assistant know the owner's local time.
        setDelegateConfig: (changes) =>
            laravelP2p('/delegate-config', {
                method: 'PUT',
                headers: { 'content-type': 'application/json' },
                body: JSON.stringify({ ...changes, timezone: Intl.DateTimeFormat().resolvedOptions().timeZone }),
            }),

        // — first contact: nearby LAN (mDNS) and handle search (presence cache) —
        lan: p2p.lan,
        presence: p2p.presence,

        sendFile: (peer, file) => p2p.sendFile(peer, file),
        fileUrl: (id) => p2p.fileUrl(id),
        // Pull file bytes from the sender (lite store-and-forward). Returns {ok, cached?, size?}.
        pullFile: (peer, id) => p2p.pullFile(peer, id),

        signal: (peer, data) => p2p.signal(peer, data),
        iceServers: () => p2p.iceServers?.() ?? [],

        topicFor,
    };
}

// Laravel control plane (contacts/config/delegate), used directly for concepts the domain-blind P2P kernel lacks (e.g. AI delegate proxy). `/api/p2p/*` routes are core, CSRF-exempt.
async function laravelP2p(path, opts = {}) {
    const r = await fetch(`/api/p2p${path}`, { credentials: 'same-origin', ...opts });
    if (!r.ok) throw new Error(`p2p api ${path} → ${r.status}`);
    return r.json().catch(() => ({}));
}

// Fold CRDT doc entries (key `msg:`/`react:`/`receipt:`) into a time-ordered message list:
// [{author,text,ts,edited,replyTo,file,reactions,origin,status?,readBy?}]. reactions = { reactor: emoji }.
// Exported for tests (lib/__tests__/history.test.js); it decides message order and uniqueness.
export async function crdtHistory(p2p, topic, self) {
    const myId = await self();
    const entries = await p2p.doc(topic).entries();
    const msgs = new Map(); // `${author}:${ts}` → message
    const reactions = {}; // `${author}:${ts}` → { reactor: emoji }
    const receipts = {}; // `${author}:${ts}` → { read:Set, delivered:Set }
    const deletions = {}; // `${author}:${ts}` → deleter id (unverified claim)
    const edits = {}; // `${author}:${ts}` → edited text

    for (const [key, val] of Object.entries(entries)) {
        if (key.startsWith('msg:')) {
            // msg:{author}:{ts} (endpoint_id hex has no ':', so split is safe)
            const p = key.split(':');
            const author = p[1];
            const ts = Number(p[2]);
            const v = val || {};
            msgs.set(`${author}:${ts}`, {
                author,
                locked: isLockedValue(val),
                text: v.text ?? '',
                ts,
                edited: !!v.edited,
                replyTo: v.replyTo || null,
                file: v.file || null, // file/voice metadata persisted in the doc
                origin: v.origin === 'ai_proxy' ? 'ai_proxy' : 'human',
                sys: v.sys || null,
                deleted: !!v.deleted,
            });
        } else if (key.startsWith('del:')) {
            const d = parseDelKey(key);
            const by = deletedBy(val);
            if (d && by) deletions[`${d.author}:${d.ts}`] = by;
        } else if (key.startsWith('edit:')) {
            const d = parseEditKey(key);
            const text = editedText(val);
            if (d && text != null) edits[`${d.author}:${d.ts}`] = text;
        } else if (key.startsWith('react:')) {
            // react:{msgAuthor}:{msgTs}:{reactor} = emoji
            if (val == null) continue;
            const p = key.split(':');
            const rk = `${p[1]}:${p[2]}`;
            (reactions[rk] ||= {})[p[3]] = val;
        } else if (key.startsWith('receipt:')) {
            // receipt:{reader}:{msgAuthor}:{msgTs} = 'read'|'delivered'
            if (val == null) continue;
            const p = key.split(':');
            const reader = p[1];
            const rk = `${p[2]}:${p[3]}`;
            const r = (receipts[rk] ||= { read: new Set(), delivered: new Set() });
            if (val === 'read') r.read.add(reader);
            else if (val === 'delivered') r.delivered.add(reader);
        }
    }

    // A read receipt is written once for the newest message seen, so it also covers every older one.
    const readUpTo = new Map();
    for (const [rk, rc] of Object.entries(receipts)) {
        const [author, ts] = rk.split(':');
        if (author !== myId) continue;
        for (const reader of rc.read) readUpTo.set(reader, Math.max(readUpTo.get(reader) ?? 0, Number(ts)));
    }

    // My own `read` receipt per author marks what I already saw, so unread counts can be rebuilt after a reload.
    const myReadUpTo = new Map();
    for (const [rk, rc] of Object.entries(receipts)) {
        if (!rc.read.has(myId)) continue;
        const [author, ts] = rk.split(':');
        myReadUpTo.set(author, Math.max(myReadUpTo.get(author) ?? 0, Number(ts)));
    }

    const out = [];
    for (const [rk, m] of msgs) {
        if (m.author !== myId) m.readByMe = m.ts <= (myReadUpTo.get(m.author) ?? 0);
        if (edits[rk] != null) Object.assign(m, withEdit(m, edits[rk]), { editText: edits[rk] });
        const rx = reactions[rk];
        if (rx) m.reactions = rx;
        if (deletions[rk]) m.deletedBy = deletions[rk];
        // Own message status from receipts; the "all members" rule is applied by the store, which knows the members.
        if (m.author === myId) {
            const rc = receipts[rk];
            m.readBy = new Set([...readUpTo].filter(([, upTo]) => upTo >= m.ts).map(([reader]) => reader));
            m.deliveredBy = new Set(rc ? rc.delivered : []);
            m.status = m.readBy.size ? 'read' : m.deliveredBy.size ? 'delivered' : 'sent';
        }
        out.push(m);
    }
    out.sort((a, b) => a.ts - b.ts);
    return out;
}
