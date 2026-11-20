// Conversation engine: list, active thread, receipts/status, send/edit/react/file actions. The kernel is domain-blind; message/edit/reaction/receipt shapes are doc key conventions (see service.js).

import { sameDay, fmtDayLabel } from '../lib/time.js';
import { shortId, uuid } from '../lib/format.js';
import { parseInvite } from '../lib/invites.js';
import { cardPreview, encodeCard, parseCard } from '../lib/card.js';
import { labelFor, ownerOf } from '@dlabsos/kernel/lib/cardRegistry.js';
import { tSync, locale } from '@dlabsos/i18n';
import { get } from 'svelte/store';
import { parseGroupKey } from '../lib/groupkeys.js';
import { groupKeys } from '../lib/groups.js';
import { mentionsMe } from '../lib/mentions.js';
import { mediaKind } from '../lib/media.js';
import { createBlobTracker } from '../lib/blobs.js';
import { isLockedValue } from '../lib/crypto.js';
import { windowMessages } from '../lib/window.js';
import { msgKey, insertSorted, indexList, findOwnEcho, orderTs } from '../lib/thread.js';

// Status never moves backwards; 'failed' is locked so the user can retry.
const STATUS_RANK = { sending: 0, queued: 1, sent: 2, delivered: 3, read: 4 };
// Broadcast (safe to use sent_at as a stand-in for server_ts) means rank >= 'sent'.
const broadcastReady = (m) => (STATUS_RANK[m?.status] ?? 0) >= STATUS_RANK.sent;

const tr = (key, params) => tSync(key, params, 'dchat');

export function createConversationsStore({ svc, focus, toast, hub }) {
    const emitToast = (m) => toast?.(m);
    const myId = () => hub.identity.myId;

    let convMeta = $state({}); // topic → { text, ts, author, unread, mentioned }
    let convFlags = $state({}); // conv.id → { muted }
    let selectedId = $state(null); // active conversation id (c<id>/g<id>)
    let currentTopic = $state(null);
    let messages = $state([]); // active thread (derived from byTopic[currentTopic])
    let blobState = $state({}); // blob id → undefined|'pending'|'ready'|'missing'

    const byTopic = new Map();
    const idxByTopic = new Map();     // topic → Map(`author:server_ts` → message)
    // The state map is replaced, not mutated, so MessageBubble re-renders when bytes land or fail.
    const blobs = createBlobTracker({
        svc,
        getState: () => blobState,
        setState: (next) => { blobState = next; },
        messages: () => byTopic.values(),
    });
    const { mediaSrc, blobStatus, ensureBlob, retryBlob } = blobs;
    // topic → join promise, so a send right after a join waits for the join and its key registration.
    const joined = new Map();
    const lastReadSent = {}; // `${topic}:${author}` → highest ts already acked

    const convList = $derived(buildConvList());
    const selected = $derived(convList.find((c) => c.id === selectedId) || null);

    function buildConvList() {
        const id = myId();
        const direct = hub.contacts.contacts
            .filter((c) => hub.contacts.knownContactIds.has(c.endpoint_id))
            .map((c) => ({
                kind: 'direct', id: 'c' + c.endpoint_id, cid: c.endpoint_id, contact: c,
                title: c.name || shortId(c.endpoint_id), peer: c.endpoint_id,
                topic: hub.contacts.topicByContact[c.endpoint_id], members: [id, c.endpoint_id],
            }));
        const group = hub.groups.groups.map((g) => ({
            kind: 'group', id: 'g' + g.id, gid: g.id, group: g,
            title: g.title, topic: g.topic, members: [id, ...(g.members || [])],
        }));
        return [...direct, ...group]
            .filter((x) => x.topic)
            .map((x) => ({ ...x, ...(convFlags[x.id] || {}) }))
            .sort((a, b) => (convMeta[b.topic]?.ts || 0) - (convMeta[a.topic]?.ts || 0));
    }

    // Filtered conversation list; tab: 'all' | 'unread' | 'groups'.
    function filterConversations(search, tab = 'all') {
        const q = (search || '').trim().toLowerCase();
        const matched = q
            ? convList.filter((c) => c.title.toLowerCase().includes(q) || (c.peer || '').includes(q))
            : convList;
        const byTab = (c) => {
            if (tab === 'unread') return !!convMeta[c.topic]?.unread && !c.muted;
            if (tab === 'groups') return c.kind === 'group';
            return true;
        };
        return matched.filter(byTab);
    }
    function tabCounts() {
        return {
            unread: convList.filter((c) => convMeta[c.topic]?.unread && !c.muted).length,
            groups: convList.filter((c) => c.kind === 'group').length,
        };
    }
    // The window is applied to the message list, not to the built rows: cutting rows could split a day separator from its message. `matchCount` still counts every match so search totals do not shrink with the render limit.
    function threadRows(searchOpen, query, shown) {
        const q = (query || '').trim().toLowerCase();
        const semua = searchOpen && q
            ? messages.filter((m) => (m.text || '').toLowerCase().includes(q))
            : messages;
        const w = windowMessages(semua, shown);
        const list = w.list;
        const out = [];
        let lastDay = null;
        for (let i = 0; i < list.length; i++) {
            const m = list[i];
            if (lastDay === null || !sameDay(lastDay, m.sent_at)) {
                out.push({ type: 'day', id: 'd' + m.id, label: fmtDayLabel(m.sent_at, tr, get(locale)) });
                lastDay = m.sent_at;
            }
            const prev = list[i - 1];
            const groupStart = !prev || prev.author !== m.author || !sameDay(prev.sent_at, m.sent_at) || m.sent_at - prev.sent_at > 60000;
            out.push({ type: 'msg', id: m.id, m, groupStart });
        }
        return { rows: out, matchCount: semua.length, hiddenCount: w.hiddenCount, hasOlder: w.hasOlder };
    }
    // Mention candidates (groups): members other than self whose name matches the query after '@'.
    function mentionCandidatesFor(query) {
        if (!selected || selected.kind !== 'group') return [];
        const q = (query || '').toLowerCase();
        return (selected.members || [])
            .filter((id) => id !== myId())
            .map((id) => ({ id, name: senderName(id) }))
            .filter((c) => c.name.toLowerCase().includes(q));
    }

    function senderName(id) { return hub.contacts.senderName(id); }

    function setList(topic, list) {
        byTopic.set(topic, list);
        idxByTopic.set(topic, indexList(list));
    }
    function indexOf(topic) {
        let idx = idxByTopic.get(topic);
        if (!idx) { idx = indexList(byTopic.get(topic) ?? []); idxByTopic.set(topic, idx); }
        return idx;
    }
    function track(topic, m) {
        if (m.server_ts != null) indexOf(topic).set(msgKey(m.author, m.server_ts), m);
    }
    function findMsg(topic, author, ts) { return indexOf(topic).get(msgKey(author, ts)); }

    // A catch-up sync fires hundreds of events in one tick; copying the thread and convMeta once per tick keeps it linear.
    let flushQueued = false;
    let threadDirty = false;
    let metaDraft = null;
    function scheduleFlush() {
        if (flushQueued) return;
        flushQueued = true;
        queueMicrotask(flush);
    }
    function flush() {
        flushQueued = false;
        if (threadDirty) {
            threadDirty = false;
            messages = [...(byTopic.get(currentTopic) ?? [])];
        }
        if (metaDraft) {
            convMeta = metaDraft;
            metaDraft = null;
        }
    }
    function metaNow() { return metaDraft ?? convMeta; }
    function writeMeta(topic, value) {
        if (!metaDraft) { metaDraft = { ...convMeta }; scheduleFlush(); }
        metaDraft[topic] = value;
    }

    function bump(topic, list) {
        byTopic.set(topic, list);
        if (topic === currentTopic) { threadDirty = true; scheduleFlush(); }
    }
    function touchMeta(topic, m, incUnread = false, mentioned = false) {
        const prev = metaNow()[topic] || { unread: 0 };
        writeMeta(topic, {
            text: m.card ? '📦 ' + cardPreview(m.card, { labelFor, ownerOf, t: (key, params) => tSync(key, params, 'dchat') })
                : m.invite ? tr('store.previewInvite', { title: m.invite.title })
                : m.file
                ? (m.file.voice ? tr('store.previewVoice')
                    : m.file.media === 'image' ? tr('store.previewPhoto')
                    : m.file.media === 'video' ? tr('store.previewVideo')
                    : '📎 ' + (m.file.name || tr('store.fileFallback')))
                : m.text,
            ts: m.sent_at,
            author: m.author,
            unread: incUnread ? (prev.unread || 0) + 1 : prev.unread || 0,
            mentioned: (prev.mentioned || false) || (incUnread && mentioned),
        });
    }
    // Card labels come from owner catalogs that load after boot; re-derive previews whose last message is a card.
    function refreshCardPreviews() {
        for (const topic of Object.keys(convMeta)) {
            const last = (byTopic.get(topic) ?? []).at(-1);
            if (last?.card) touchMeta(topic, last);
        }
    }
    function clearUnread(topic) {
        const cur = metaNow()[topic];
        if (cur?.unread || cur?.mentioned) writeMeta(topic, { ...cur, unread: 0, mentioned: false });
    }

    // Fold record from the CRDT doc (svc.crdtHistory) → UI message shape.
    function fromCrdt(m) {
        const ts = Number(m.ts);
        return {
            id: uuid(), author: m.author, text: m.text, locked: !!m.locked, sent_at: ts, server_ts: ts,
            status: m.author === myId() ? (m.status || 'sent') : undefined,
            readBy: m.readBy,
            replyTo: m.replyTo ? { author: m.replyTo.author, ts: Number(m.replyTo.ts) } : null,
            edited: !!m.edited,
            file: m.file || null,
            origin: m.origin === 'ai_proxy' ? 'ai_proxy' : 'human',
            reactions: m.reactions || undefined,
            invite: m.text ? parseInvite(m.text) : null,
            card: m.text ? parseCard(m.text) : null,
        };
    }

    function advanceStatus(evt, newStatus) {
        const list = byTopic.get(evt.topic) ?? [];
        const behind = (m) => m.author === myId() && m.status !== 'failed' && (STATUS_RANK[m.status] ?? 0) < STATUS_RANK[newStatus];
        if (newStatus !== 'read') {
            const m = findMsg(evt.topic, myId(), evt.ts);
            if (m && behind(m)) { m.status = newStatus; bump(evt.topic, list); }
            return;
        }
        let changed = false;
        for (const m of list) {
            if (!behind(m)) continue;
            // 'read' is cumulative. Falls back to sent_at ONLY for broadcast messages (rank >= 'sent') that have no server_ts yet.
            const mts = m.server_ts ?? (broadcastReady(m) ? m.sent_at : undefined);
            if (mts != null && mts <= evt.ts) { m.status = newStatus; changed = true; }
        }
        if (changed) bump(evt.topic, list);
    }

    // Who-aware read receipts: 'read' only when ALL other members read; partial stays 'delivered' + "Read N/M". Unifies 1:1 and groups.
    function onRead(evt) {
        const list = byTopic.get(evt.topic) ?? [];
        const conv = convList.find((c) => c.topic === evt.topic);
        const totalOthers = conv ? Math.max(1, conv.members.filter((m) => m !== myId()).length) : 1;
        let changed = false;
        for (const m of list) {
            const mts = m.server_ts ?? (broadcastReady(m) ? m.sent_at : undefined);
            if (m.author !== myId() || m.status === 'failed' || !mts || mts > evt.ts) continue;
            if (!m.readBy) m.readBy = new Set();
            if (!m.readBy.has(evt.by)) { m.readBy.add(evt.by); changed = true; }
            const target = m.readBy.size >= totalOthers ? 'read' : 'delivered';
            if ((STATUS_RANK[m.status] ?? 0) < STATUS_RANK[target]) { m.status = target; changed = true; }
        }
        if (changed) bump(evt.topic, list);
    }

    function readerRows(m) {
        if (!selected || selected.kind !== 'group') return [];
        const readBy = m.readBy || new Set();
        return selected.members
            .filter((id) => id !== myId())
            .map((id) => ({ id, name: senderName(id), read: readBy.has(id) }))
            .sort((a, b) => (a.read === b.read ? 0 : a.read ? -1 : 1));
    }

    // Mark 'read' to the author of each unread incoming message — one dial per (topic, author).
    function markThreadRead(conv, list) {
        if (!conv || !svc) return;
        const latestByAuthor = new Map();
        for (const m of list) {
            if (m.author === myId() || !m.server_ts) continue;
            const cur = latestByAuthor.get(m.author) ?? 0;
            if (m.server_ts > cur) latestByAuthor.set(m.author, m.server_ts);
        }
        for (const [author, ts] of latestByAuthor) {
            const key = `${conv.topic}:${author}`;
            if ((lastReadSent[key] ?? 0) >= ts) continue;
            lastReadSent[key] = ts;
            svc.markRead(conv.topic, author, ts).catch(() => {});
        }
    }

    // Called by the focus store on blur→focus: marks the open conversation as read.
    function flushRead() {
        if (!focus.windowActive || !currentTopic) return;
        const conv = convList.find((c) => c.topic === currentTopic);
        if (!conv) return;
        const list = byTopic.get(currentTopic) ?? [];
        clearUnread(currentTopic);
        markThreadRead(conv, list);
    }

    // Single incoming-event path, routed by key prefix.
    function onChange(evt) {
        const { topic, key, value } = evt;
        if (key.startsWith('msg:')) {
            if (value == null) return; // chat messages are never deleted
            const rest = key.slice(4);
            const idx = rest.lastIndexOf(':');
            const author = rest.slice(0, idx);
            const ts = Number(rest.slice(idx + 1));
            applyMsg(topic, author, ts, value);
        } else if (key.startsWith('react:')) {
            const p = key.split(':'); // react:{msgAuthor}:{msgTs}:{reactor}
            applyReaction(topic, p[1], Number(p[2]), p[3], value);
        } else if (key.startsWith('receipt:')) {
            onReceiptChange(topic, key, value);
        }
    }

    function applyMsg(topic, author, ts, val) {
        // Group key rotation rides a 1:1 message (sentinel `dchat:groupkey:`); it is consumed here and never reaches the message list because it carries a raw key. Sender verification lives in `groups.acceptGroupKey`.
        const rotation = val?.text ? parseGroupKey(val.text) : null;
        if (rotation) {
            if (author !== myId()) hub.groups.acceptGroupKey(rotation, author);
            return;
        }
        const list = byTopic.get(topic) ?? [];
        // Already present (LWW edit / duplicate sync): update in place; own optimistic echo is matched by text.
        const existing = findMsg(topic, author, ts);
        const awaitingEcho = existing?._pending && !existing._echoed;
        if (author === myId() && (!existing || awaitingEcho)) {
            const pending = awaitingEcho ? existing : findOwnEcho(list, myId(), ts, val.text);
            if (pending) {
                pending._echoed = true; pending.server_ts = ts; pending.sent_at = ts;
                pending.edited = !!val.edited;
                if (val.replyTo) pending.replyTo = val.replyTo;
                track(topic, pending);
                bump(topic, list);
                return;
            }
        }
        if (existing) {
            existing.text = val.text;
            existing.edited = !!val.edited;
            existing.invite = val.text ? parseInvite(val.text) : null;
            existing.card = val.text ? parseCard(val.text) : null;
            if (val.file) existing.file = val.file;
            bump(topic, list);
            return;
        }
        const msg = {
            id: uuid(), author, text: val.text, locked: isLockedValue(val), sent_at: ts, server_ts: ts,
            status: author === myId() ? 'sent' : undefined,
            replyTo: val.replyTo || null,
            edited: !!val.edited,
            file: val.file || null,
            origin: val.origin === 'ai_proxy' ? 'ai_proxy' : 'human',
            invite: val.text ? parseInvite(val.text) : null,
            card: val.text ? parseCard(val.text) : null,
        };
        insertSorted(list, msg);
        track(topic, msg);
        bump(topic, list);
        // Honest: 'seen' only when the window is active AND the topic is open.
        const seen = author === myId() || focus.isViewing(topic, currentTopic);
        touchMeta(topic, msg, !seen, mentionsMe(msg.text, myId()));
        if (author !== myId()) {
            // They messaged first: surface the 1:1 conversation in the sidebar (like startDirect).
            hub.contacts.ensureInboundSurfaced(topic, author).catch(() => {});
            if (seen) markThreadRead(selected, list);
            else svc.markDelivered(topic, author, ts).catch(() => {});
        }
    }

    function applyReaction(topic, msgAuthor, msgTs, reactor, emoji) {
        const list = byTopic.get(topic) ?? [];
        const target = findMsg(topic, msgAuthor, msgTs);
        if (!target) return;
        if (!target.reactions) target.reactions = {};
        if (emoji == null) delete target.reactions[reactor];
        else target.reactions[reactor] = emoji;
        bump(topic, list);
    }

    function onReceiptChange(topic, key, value) {
        if (value == null) return;
        const p = key.split(':'); // receipt:{reader}:{msgAuthor}:{msgTs}
        const reader = p[1];
        const msgAuthor = p[2];
        const ts = Number(p[3]);
        if (msgAuthor !== myId()) return;
        if (value === 'read') onRead({ topic, author: myId(), ts, by: reader });
        else if (value === 'delivered') advanceStatus({ topic, ts }, 'delivered');
    }
    // 1:1 transport ACK: mailbox 'delivered' event (topic `mailbox:dchat:{author}:{ts}`) raises our message from 'queued' to 'sent'.
    function onMailboxDelivered(evt) {
        const m = /^mailbox:dchat:(.+):(\d+)$/.exec(evt?.topic || '');
        if (!m) return;
        const author = m[1];
        const ts = Number(m[2]);
        if (author !== myId()) return;
        for (const topic of byTopic.keys()) {
            if (findMsg(topic, myId(), ts)) advanceStatus({ topic, ts }, 'sent');
        }
    }
    // Peer back online: resolve queued messages to sent and re-pull file bytes that never arrived; bytes can only be pulled while the SENDER is online.
    function onPresence(evt) {
        hub.presence.onPresence(evt);
        if (evt.online) {
            resolveQueued(evt.peer);
            blobs.retryMissingBlobsFrom(evt.peer);
        }
    }
    function resolveQueued(peer) {
        for (const [topic, list] of byTopic.entries()) {
            let changed = false;
            for (const m of list) {
                if (m.author === myId() && m.status === 'queued' && conversationHasPeer(topic, peer)) {
                    m.status = 'sent'; changed = true;
                }
            }
            if (changed) bump(topic, list);
        }
    }
    function conversationHasPeer(topic, peer) {
        const conv = convList.find((c) => c.topic === topic);
        return conv ? conv.members.includes(peer) : false;
    }

    async function onFile(evt) { blobs.markReady(evt?.id); }
    function onFileProgress() {}
    // Daemon 'resync' (SSE fell behind): reload every joined topic from the CRDT (deduped).
    async function onResync() {
        for (const topic of joined.keys()) {
            let hist;
            try { hist = await svc.crdtHistory(topic); } catch (_) { continue; }
            const list = byTopic.get(topic) ?? [];
            let changed = false;
            for (const m of hist) {
                if (findMsg(topic, m.author, Number(m.ts))) continue;
                const msg = fromCrdt(m);
                insertSorted(list, msg);
                track(topic, msg);
                changed = true;
            }
            if (changed) {
                bump(topic, list);
                const last = list[list.length - 1];
                if (last) touchMeta(topic, last);
            }
        }
    }

    async function deliver(topic, text, existing, replyTo = null) {
        const peerOnline = selected && (selected.kind === 'group'
            ? (selected.members || []).some((m) => m !== myId() && hub.presence.isPeerConnectedInTopic(topic, m))
            : hub.presence.isPeerConnectedInTopic(topic, selected.peer));
        const list = byTopic.get(topic) ?? [];
        let msg = existing;
        if (msg) { msg.status = 'sending'; msg._pending = true; msg._echoed = false; }
        else {
            msg = { id: uuid(), author: myId(), text, sent_at: Date.now(), status: 'sending', _pending: true, _echoed: false, replyTo };
            list.push(msg);
        }
        bump(topic, list);
        touchMeta(topic, msg);
        const isDirect = selected && selected.kind === 'direct';
        try {
            const res = await svc.send(topic, text, msg.replyTo, isDirect ? selected.peer : null);
            if (res?.ts && msg.server_ts == null) { msg.server_ts = res.ts; track(topic, msg); }
            // Honest status: 1:1 starts 'queued' and becomes 'sent' ONLY on the mailbox 'delivered' event; groups have no mailbox/ACK, so they use the connectivity heuristic.
            msg.status = isDirect ? 'queued' : (peerOnline ? 'sent' : 'queued');
        } catch (_) {
            msg.status = 'failed';
            emitToast({ message: tr('store.sendFailed'), variant: 'danger' });
        }
        bump(topic, list);
    }
    function retry(m) { if (currentTopic) deliver(currentTopic, m.text, m, m.replyTo); }

    async function editMessage(m, text) {
        if (!m || !currentTopic) return;
        const prevText = m.text;
        m.text = text; m.edited = true; // optimistic
        bump(currentTopic, byTopic.get(currentTopic) ?? []);
        try {
            await svc.editMessage(currentTopic, m.server_ts, text);
        } catch (_) {
            m.text = prevText; // roll back
            bump(currentTopic, byTopic.get(currentTopic) ?? []);
            emitToast({ message: tr('store.editFailed'), variant: 'danger' });
        }
    }

    function toggleReaction(m, emoji) {
        if (!m.server_ts) return; // still 'sending', no server identity yet
        if (!m.reactions) m.reactions = {};
        const prev = m.reactions[myId()];
        const op = prev === emoji ? 'remove' : 'add';
        if (op === 'remove') delete m.reactions[myId()]; else m.reactions[myId()] = emoji;
        bump(currentTopic, byTopic.get(currentTopic) ?? []);
        svc.react(currentTopic, m.author, m.server_ts, emoji, op).catch(() => {
            if (prev === undefined) delete m.reactions[myId()]; else m.reactions[myId()] = prev;
            bump(currentTopic, byTopic.get(currentTopic) ?? []);
            emitToast({ message: tr('store.reactionFailed'), variant: 'danger' });
        });
    }
    function reactionChips(m) {
        if (!m.reactions) return [];
        const by = {};
        for (const [reactor, emoji] of Object.entries(m.reactions)) {
            if (!emoji) continue;
            (by[emoji] ||= { count: 0, byMe: false }).count++;
            if (reactor === myId()) by[emoji].byMe = true;
        }
        return Object.entries(by).map(([emoji, v]) => ({ emoji, count: v.count, byMe: v.byMe }));
    }

    // Quote text for the bubble preview.
    function resolveQuote(replyTo, decodeText) {
        if (!replyTo) return null;
        const m = messages.find((x) => x.author === replyTo.author && x.server_ts === replyTo.ts);
        return { text: m?.file ? '📎 ' + (m.file.name || tr('store.fileFallback')) : (m ? decodeText(m.text) : null), name: senderName(replyTo.author) };
    }

    // `queued` (peer offline at send) is not a failure: the daemon already stored the bytes and issued an id, so the message is recorded and the receiver pulls the bytes once we are online.
    async function sendFile(file) {
        if (!file || !selected || selected.kind !== 'direct') return;
        const media = mediaKind(file.name, file.type);
        const peerName = senderName(selected.peer);
        try {
            const res = await svc.sendFile(selected.peer, file);
            await svc.sendFileMessage(currentTopic, { name: file.name, size: file.size, id: res?.id, media }, selected.peer);
            if (res?.queued) emitToast({ message: tr('store.fileQueued', { name: peerName }) });
        } catch (_) {
            emitToast({ message: tr('store.fileFailed'), variant: 'danger' });
        }
    }
    /** Send a card as a normal message; called by contributing packages via `ctx.cards.send`. */
    async function sendCard(peer, card) {
        const conv = convList.find((c) => c.kind === 'direct' && c.peer === peer);
        const topic = conv?.topic ?? (selected?.kind === 'direct' && selected.peer === peer ? currentTopic : null);
        if (!topic) return false;
        await svc.send(topic, encodeCard(card), null, peer);
        return true;
    }

    async function sendVoice(blob, durationMs) {
        if (!selected || selected.kind !== 'direct') return;
        const name = `dchat-voice-${Math.max(0, Math.round(durationMs))}.webm`;
        const file = new File([blob], name, { type: blob.type || 'audio/webm' });
        const peerName = senderName(selected.peer);
        try {
            const res = await svc.sendFile(selected.peer, file);
            await svc.sendFileMessage(currentTopic, { name, size: file.size, id: res?.id, voice: true, durationMs }, selected.peer);
            if (res?.queued) emitToast({ message: tr('store.voiceQueued', { name: peerName }) });
        } catch (_) {
            emitToast({ message: tr('store.voiceFailed'), variant: 'danger' });
        }
    }

    async function registerKey(conv) {
        if (conv.kind === 'direct' && conv.peer) {
            try { await svc.setDocKey(conv.topic, { peer: conv.peer }); } catch (_) { /* retried on next join */ }
        } else if (conv.kind === 'group') {
            // Every key this group ever used, oldest → newest: the kernel encrypts with the last registered and still tries the rest to decrypt, so pre-rotation messages stay readable.
            for (const k of [...groupKeys(conv.group || {})].reverse()) {
                try { await svc.setDocKey(conv.topic, { keyHex: k.hex }); } catch (_) { /* retried on next join */ }
            }
        }
    }
    function ensureJoined(conv) {
        const pending = joined.get(conv.topic);
        if (pending) return pending;
        const promise = joinAndLoad(conv, () => { if (joined.get(conv.topic) === promise) joined.delete(conv.topic); });
        joined.set(conv.topic, promise);
        return promise;
    }
    async function joinAndLoad(conv, forget) {
        try { await svc.join(conv.topic, conv.members); } catch (_) { forget(); return; }
        await registerKey(conv);
        try {
            const hist = await svc.crdtHistory(conv.topic);
            // A rotation that arrived while the browser was closed is folded into the doc by the headless listener; consume it here, otherwise the newest group messages show as `dlenc1:` until the next rotation. It is also filtered out of the message list.
            const loaded = [];
            for (const m of hist) {
                const rotation = m?.text ? parseGroupKey(m.text) : null;
                if (rotation) {
                    if (m.author !== myId()) hub.groups.acceptGroupKey(rotation, m.author);
                    continue;
                }
                loaded.push(fromCrdt(m));
            }
            setList(conv.topic, loaded);
        } catch (_) { if (!byTopic.has(conv.topic)) setList(conv.topic, []); }
    }
    // Join a raw topic (used by groups.inviteToGroup for the inviter↔invitee 1:1 topic).
    function ensureJoinedTopic(topic, members) {
        const pending = joined.get(topic);
        if (pending) return pending;
        const promise = svc.join(topic, members).then(() => {}, () => { if (joined.get(topic) === promise) joined.delete(topic); });
        joined.set(topic, promise);
        return promise;
    }

    async function joinAllKnown() {
        await Promise.all(convList.map(async (c) => {
            await ensureJoined(c);
            const list = byTopic.get(c.topic) ?? [];
            const last = list[list.length - 1];
            if (last) touchMeta(c.topic, last);
        }));
    }

    // Surface 1:1 conversations whose messages were folded into the doc while the app was CLOSED but whose topic this FE never joined. Positive check (topic === topicFor(myId, author)) ensures only real 1:1 topics are surfaced.
    async function surfaceOfflineDocs() {
        if (!myId()) return;
        let docs;
        try { docs = await svc.listDocs(); } catch (_) { return; }
        const knownTopics = new Set([...convList.map((c) => c.topic), ...hub.groups.groups.map((g) => g.topic)]);
        let surfacedAny = false;
        for (const d of docs) {
            const topic = d?.topic;
            if (!topic || knownTopics.has(topic)) continue;
            let entries;
            try { entries = await svc.crdtHistory(topic); } catch (_) { continue; }
            const authors = new Set(entries.map((m) => m.author).filter((a) => a && a !== myId()));
            const before = hub.contacts.knownContactIds.size;
            for (const author of authors) await hub.contacts.ensureInboundSurfaced(topic, author);
            if (hub.contacts.knownContactIds.size > before) surfacedAny = true;
        }
        if (surfacedAny) joinAllKnown();
    }

    async function open(conv) {
        selectedId = conv.id;
        currentTopic = conv.topic;
        await ensureJoined(conv);
        await registerKey(conv); // idempotent
        // Decryption race repair (late-joined group): messages may be folded before the key is registered → empty bubble. Gated on "a non-self message with empty text (not a file)".
        const cur = byTopic.get(conv.topic) ?? [];
        if (cur.some((m) => m.author !== myId() && !m.text && !m.file)) {
            try {
                const hist = (await svc.crdtHistory(conv.topic)).map(fromCrdt);
                const pending = cur.filter((m) => m._pending && !m._echoed);
                setList(conv.topic, [...hist, ...pending].sort((a, b) => orderTs(a) - orderTs(b)));
            } catch (_) { /* keep the existing byTopic */ }
        }
        const list = byTopic.get(conv.topic) ?? [];
        messages = [...list];
        const last = list[list.length - 1];
        if (last) touchMeta(conv.topic, last);
        clearUnread(conv.topic);
        if (focus.windowActive) markThreadRead(conv, list);
    }

    function afterRemove(conv) {
        byTopic.delete(conv.topic);
        idxByTopic.delete(conv.topic);
        // `joined` MUST be cleared once the history is really deleted (svc.forgetDoc drops the gossip subscription in the daemon); otherwise ensureJoined returns early when the same contact writes again and the new conversation stays silent.
        joined.delete(conv.topic);
        if (selectedId === conv.id) { selectedId = null; currentTopic = null; messages = []; }
    }
    // Called by the view after contacts.removeContact / groups.removeGroupLocal.
    function closeIfActive(conv) { afterRemove(conv); }

    function loadFlags() {
        const id = myId();
        try {
            const raw = localStorage.getItem('dchatv2.flags.' + id);
            if (raw != null) return JSON.parse(raw) || {};
        } catch (_) {}
        // Seed once from the old `dchat.flags.*` key, keeping ONLY `muted`.
        try {
            const legacy = JSON.parse(localStorage.getItem('dchat.flags.' + id) || '{}') || {};
            const seeded = {};
            for (const [k, v] of Object.entries(legacy)) if (v?.muted) seeded[k] = { muted: true };
            return seeded;
        } catch (_) { return {}; }
    }
    function saveFlags() {
        try { localStorage.setItem('dchatv2.flags.' + myId(), JSON.stringify(convFlags)); } catch (_) {}
    }
    function toggleMute(conv) {
        const f = convFlags[conv.id] || {};
        convFlags = { ...convFlags, [conv.id]: { ...f, muted: !f.muted } };
        saveFlags();
    }

    function boot() {
        convFlags = loadFlags();
        joinAllKnown();
        surfaceOfflineDocs();
    }

    // Reset thread UI on select (called by the view before open) — clears optimistic leftovers.
    function setSelected(id, topic) { selectedId = id; currentTopic = topic; }

    return {
        get convMeta() { return convMeta; },
        get convFlags() { return convFlags; },
        get messages() { return messages; },
        get currentTopic() { return currentTopic; },
        get selectedId() { return selectedId; },
        get convList() { return convList; },
        get selected() { return selected; },
        filterConversations, tabCounts, threadRows, mentionCandidatesFor,
        senderName, reactionChips, readerRows, resolveQuote, mediaSrc, blobStatus, ensureBlob, retryBlob,
        onChange, onPresence, onMailboxDelivered, onFile, onFileProgress, onResync,
        open, deliver, retry, editMessage, toggleReaction, sendFile, sendVoice, sendCard,
        joinAllKnown, ensureJoined, ensureJoinedTopic, surfaceOfflineDocs, flushRead,
        toggleMute, closeIfActive, boot, setSelected, refreshCardPreviews,
    };
}
