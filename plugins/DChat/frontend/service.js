// All p2p calls go through this seam; stores and components depend on `svc`, not raw `ctx.p2p`.
// WIRE CONTRACT, DO NOT CHANGE: the `dchat` mailbox app, doc key conventions (`msg:/react:/receipt:`), topic derivation and message value shapes (`{text,replyTo,origin}` / `{file,origin}`) are shared with other peers and the core offline fold.

import { topicFor } from './lib/topic.js';
import { isLockedValue } from './lib/crypto.js';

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

    // Local receipt guard: 'read' wins over 'delivered'; do not write 'delivered' after 'read' for the same message (LWW could clobber it). Key = `${topic}:${msgAuthor}:${msgTs}`.
    const RECEIPT_RANK = { delivered: 1, read: 2 };
    const receiptSent = {};
    async function writeReceipt(topic, author, ts, kind) {
        const k = `${topic}:${author}:${ts}`;
        if ((RECEIPT_RANK[receiptSent[k]] ?? 0) >= RECEIPT_RANK[kind]) return;
        receiptSent[k] = kind;
        const id = await self();
        return p2p.doc(topic).put(`receipt:${id}:${author}:${ts}`, kind);
    }

    return {
        identity: () => p2p.identity(),
        status: p2p.status, // Svelte store (read via .subscribe)
        connectedPeers: p2p.connectedPeers, // Svelte store Set<endpoint_id>
        pinnedLinks: p2p.pinnedLinks, // Svelte store Map<endpoint_id,{connected,path}>
        on: (type, cb) => p2p.on(type, cb),

        // Chat is built on the kernel's generic `doc()` pipe: msg → {text,replyTo,origin,edited?}; react → emoji string; receipt → 'delivered'|'read'.
        join: (topic, members) => p2p.doc(topic).join(members),
        // Register the topic encryption key; 1:1: {peer} (ECDH), group: {keyHex}.
        setDocKey: (topic, opts) => p2p.doc(topic).setKey(opts),
        // msg:{selfId}:{ts} = {text, replyTo, origin}. 1:1 is dual-carry: besides the doc/CRDT write, the message is also deposited in the store-and-forward mailbox when `peer` is given, so it arrives even if the receiver is offline. The receiver folds it back under the same deterministic key, so the LWW merge is idempotent. Groups (no `peer`) are doc-only.
        send: async (topic, text, replyTo, peer) => {
            const id = await self();
            const ts = nextTs();
            const replyMeta = replyTo ? { author: replyTo.author, ts: replyTo.ts } : null;
            await p2p.doc(topic).put(`msg:${id}:${ts}`, { text, replyTo: replyMeta, origin: 'human' });
            if (peer) {
                p2p.mailbox('dchat')
                    .send(peer, 'msg', `${id}:${ts}`, { topic, author: id, ts, text, replyTo: replyMeta })
                    .catch(() => { /* transport failed → doc/gossip path remains; status stays honest via ACK */ });
            }
            return { author: id, ts };
        },
        // Record a FILE/voice message in the CRDT doc: metadata + content-addressed id only (bytes already sent via sendFile).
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
        // Fold a message that arrived via the mailbox into the local doc under the same `msg:{author}:{ts}` key as the gossip path (idempotent). @returns unsubscribe().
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
        // Edit OWN message (LWW overwrite of the original key), keeping the other fields of the existing value.
        editMessage: async (topic, ts, text) => {
            const id = await self();
            const key = `msg:${id}:${ts}`;
            const existing = (await p2p.doc(topic).get(key)) || {};
            return p2p.doc(topic).put(key, { ...existing, text, edited: true });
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
        markDelivered: (topic, author, ts) => writeReceipt(topic, author, ts, 'delivered'),
        crdtHistory: (topic) => crdtHistory(p2p, topic, self),
        // Topics that have doc entries (domain-blind); used to surface 1:1 conversations folded while the app was closed. @returns [{topic, count}].
        listDocs: () => p2p.listDocs(),
        // Forget a conversation's whole history on this device (delete doc + drop subscription); local only, see `doc(topic).forget()` in kernel/p2p/client.js.
        // The daemon answers HTTP 200 with `ok:false` + `galat` when the file cannot be deleted (the subscription is still dropped), and `daemonPost` only throws on non-2xx, so this must be checked here.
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

        // HUMAN→AI proxy toggle (let my assistant reply while I am away); DChat domain served straight by the Laravel control plane.
        getDelegateConfig: () => laravelP2p('/delegate-config'),
        setDelegateEnabled: (enabled) =>
            laravelP2p('/delegate-config', {
                method: 'PUT',
                headers: { 'content-type': 'application/json' },
                body: JSON.stringify({ enabled }),
            }),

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

// Rebuild conversation history by folding `msg:`/`react:`/`receipt:` doc entries into a message list. Exported for direct testing (lib/__tests__/history.test.js): it decides message ORDER and uniqueness, and its failure modes (duplicates, misplaced messages with a skewed sender clock) raise no error.
export async function crdtHistory(p2p, topic, self) {
    const myId = await self();
    const entries = await p2p.doc(topic).entries();
    const msgs = new Map(); // `${author}:${ts}` → message
    const reactions = {}; // `${author}:${ts}` → { reactor: emoji }
    const receipts = {}; // `${author}:${ts}` → { read:Set, delivered:Set }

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
            });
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

    const out = [];
    for (const [rk, m] of msgs) {
        const rx = reactions[rk];
        if (rx) m.reactions = rx;
        // Own message status from receipts (group ratio is corrected live by onRead in the store).
        if (m.author === myId) {
            const rc = receipts[rk];
            if (rc && rc.read.size) { m.status = 'read'; m.readBy = new Set(rc.read); }
            else if (rc && rc.delivered.size) { m.status = 'delivered'; }
            else m.status = 'sent';
        }
        out.push(m);
    }
    out.sort((a, b) => a.ts - b.ts);
    return out;
}
