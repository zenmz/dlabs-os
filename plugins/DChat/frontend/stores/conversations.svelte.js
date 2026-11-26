// stores/conversations.svelte.js — DChat conversation engine (runes): conversation list, active thread,
// receipts/status, and send/edit/react/file actions. The most sensitive part (LWW CRDT, status from real
// ACKs). The P2P kernel is domain-blind: message/edit/reaction/receipt shapes are doc key conventions
// (see service.js).
//
// deps: { svc, focus, toast, hub } — hub.identity.myId, hub.contacts (contacts/known/topic/
// ensureInboundSurfaced/senderName), hub.groups.groups, hub.presence (reachability).

import { sameDay, fmtDayLabel } from '../lib/time.js';
import { shortId, uuid } from '../lib/format.js';
import { parseInvite } from '../lib/invites.js';
import { cardPreview, encodeCard, parseCard } from '../lib/card.js';
import { labelFor, ownerOf } from '@dlabsos/kernel/lib/cardRegistry.js';
import { tSync, locale } from '@dlabsos/i18n';
import { get } from 'svelte/store';
import { parseGroupKey } from '../lib/groupkeys.js';
import { groupKeys, isAdminMode } from '../lib/groups.js';
import { deletedBy, deletionAllowed, parseDelKey } from '../lib/deletion.js';
import { editedText, parseEditKey, withEdit } from '../lib/edit.js';
import { decodeMentions, mentionsMe, MENTION_ALL_ID, MENTION_ALL_NAME } from '../lib/mentions.js';
import { parseSys, mapLimit } from '../lib/groupsys.js';
import { mediaKind } from '../lib/media.js';
import { createBlobTracker } from '../lib/blobs.js';
import { isLockedValue } from '../lib/crypto.js';
import { windowMessages } from '../lib/window.js';
import { matchMessage, searchConversations } from '../lib/search.js';
import { msgKey, insertSorted, indexList, findOwnEcho, orderTs, receiptStatus } from '../lib/thread.js';

// Status never moves backwards; 'failed' is locked so the user can retry.
const STATUS_RANK = { sending: 0, queued: 1, sent: 2, delivered: 3, read: 4 };
// Broadcast (safe to use sent_at as a stand-in for server_ts) means rank >= 'sent'.
const broadcastReady = (m) => (STATUS_RANK[m?.status] ?? 0) >= STATUS_RANK.sent;

const tr = (key, params) => tSync(key, params, 'dchat');

export function createConversationsStore({ svc, focus, toast, hub }) {
    const emitToast = (m) => toast?.(m);
    const myId = () => hub.identity.myId;

    // — STATE —
    let convMeta = $state({});        // topic → { text, ts, author, unread, mentioned }
    let convFlags = $state({});       // conv.id → { muted }
    let selectedId = $state(null);    // id conversation aktif (c<id>/g<id>)
    let currentTopic = $state(null);
    let messages = $state([]); // active thread (derived from byTopic[currentTopic])
    let blobState = $state({}); // blob id → undefined|'pending'|'ready'|'missing'

    const byTopic = new Map();
    const idxByTopic = new Map();     // topic → Map(`author:server_ts` → message)
    // Blob pull/track logic lives in lib/blobs.js. The status map is replaced, not mutated, so MessageBubble
    // re-renders when bytes arrive or fail.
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

    // Daftar percakapan terfilter. tab: 'all' | 'unread' | 'groups'.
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
    const decodeForSearch = (text) => decodeMentions(text, senderName);
    function searchMessages(query) {
        void convMeta; // `byTopic` is not reactive; a new message also replaces convMeta
        return searchConversations(convList, (topic) => byTopic.get(topic), query, decodeForSearch);
    }
    // Thread rows = day separators + messages (grouped runs) + search match count.
    // `shown` caps how many LAST messages become rows (lib/window.js); the window applies to messages, not rows,
    // so a day separator is never cut off from its message. `matchCount` counts all matches, not just rendered ones.
    function threadRows(searchOpen, query, shown) {
        const q = (query || '').trim().toLowerCase();
        const semua = searchOpen && q
            ? messages.filter((m) => matchMessage(m, q, decodeForSearch))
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
        const members = (selected.members || [])
            .filter((id) => id !== myId())
            .map((id) => ({ id, name: senderName(id) }))
            .filter((c) => c.name.toLowerCase().includes(q));
        return MENTION_ALL_NAME.includes(q) ? [{ id: MENTION_ALL_ID, name: MENTION_ALL_NAME }, ...members] : members;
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
            text: m.deleted ? tr('store.previewDeleted')
                : m.card ? '📦 ' + cardPreview(m.card, { labelFor, ownerOf, t: (key, params) => tSync(key, params, 'dchat') })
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
            status: m.author === myId() ? 'sent' : undefined, // raised by settleAll once members are known
            readBy: m.readBy,
            deliveredBy: m.deliveredBy,
            sys: parseSys(m),
            replyTo: m.replyTo ? { author: m.replyTo.author, ts: Number(m.replyTo.ts) } : null,
            edited: !!m.edited,
            file: m.file || null,
            origin: m.origin === 'ai_proxy' ? 'ai_proxy' : 'human',
            reactions: m.reactions || undefined,
            invite: m.text ? parseInvite(m.text) : null,
            card: m.text ? parseCard(m.text) : null,
            deletedRaw: m.deleted ? m.author : (m.deletedBy || null),
            readByMe: m.readByMe,
        };
    }

    // — receipt (delivered/read, event nyata daemon) —
    function othersOf(topic) {
        const conv = convList.find((c) => c.topic === topic);
        return conv ? conv.members.filter((id) => id !== myId()) : [];
    }
    function settle(m, others) {
        const next = receiptStatus(m, others);
        if (next === m.status) return false;
        m.status = next;
        return true;
    }
    // History only knows who sent receipts; the members-based rule is applied once the conversation is known.
    function settleAll(topic, list) {
        const others = othersOf(topic);
        for (const m of list) {
            if ('deletedRaw' in m) settleDeletion(topic, m);
            if (m.author === myId()) settle(m, others);
        }
    }

    // Mailbox ACK (1:1): advance the status of exactly one message.
    function advanceStatus(evt, newStatus) {
        const m = findMsg(evt.topic, myId(), evt.ts);
        if (!m || m.status === 'failed' || (STATUS_RANK[m.status] ?? 0) >= STATUS_RANK[newStatus]) return;
        m.status = newStatus;
        bump(evt.topic, byTopic.get(evt.topic) ?? []);
    }

    function onDelivered(evt) {
        const m = findMsg(evt.topic, myId(), evt.ts);
        if (!m || m.deliveredBy?.has(evt.by)) return;
        (m.deliveredBy ??= new Set()).add(evt.by);
        settle(m, othersOf(evt.topic));
        bump(evt.topic, byTopic.get(evt.topic) ?? []);
    }

    // Read is cumulative, so walk back from the newest and stop at the first message this reader already has.
    function onRead(evt) {
        const list = byTopic.get(evt.topic) ?? [];
        const others = othersOf(evt.topic);
        let changed = false;
        for (let i = list.length - 1; i >= 0; i--) {
            const m = list[i];
            if (m.author !== myId() || m.status === 'failed' || m.sys) continue;
            const mts = m.server_ts ?? (broadcastReady(m) ? m.sent_at : undefined);
            if (mts == null || mts > evt.ts) continue;
            if (m.readBy?.has(evt.by)) break;
            (m.readBy ??= new Set()).add(evt.by);
            settle(m, others);
            changed = true;
        }
        if (changed) bump(evt.topic, list);
    }

    // Group "message info": who has read, who only received, who has neither.
    function messageInfo(m) {
        const info = { read: [], delivered: [], pending: [] };
        if (!selected || selected.kind !== 'group') return info;
        const readBy = m.readBy || new Set();
        const deliveredBy = m.deliveredBy || new Set();
        for (const id of selected.members) {
            if (id === myId()) continue;
            const row = { id, name: senderName(id) };
            if (readBy.has(id)) info.read.push(row);
            else if (deliveredBy.has(id)) info.delivered.push(row);
            else info.pending.push(row);
        }
        return info;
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
        } else if (key.startsWith('del:')) {
            const d = parseDelKey(key);
            if (d) applyDeletion(topic, d.author, d.ts, deletedBy(value));
        } else if (key.startsWith('edit:')) {
            const d = parseEditKey(key);
            if (d) applyEdit(topic, d.author, d.ts, editedText(value));
        }
    }

    // — edits —
    // Kept for the whole session: a late mailbox fold may re-put the original `msg:` at any time.
    const knownEdits = new Map(); // `${topic}|${author}:${ts}` → edited text
    function rememberEdit(topic, m) {
        if (m.editText != null) knownEdits.set(`${topic}|${m.author}:${Number(m.ts)}`, m.editText);
    }
    function applyEdit(topic, author, ts, text) {
        if (text == null) return;
        knownEdits.set(`${topic}|${author}:${ts}`, text);
        const m = findMsg(topic, author, ts);
        if (!m || m.deleted || m.sys || m.locked || (m.edited && m.text === text)) return;
        m.text = text;
        m.edited = true;
        m.invite = parseInvite(text);
        m.card = parseCard(text);
        const list = byTopic.get(topic) ?? [];
        bump(topic, list);
        if (list[list.length - 1] === m) touchMeta(topic, m);
    }

    // — delete for everyone —
    // A `del:` key can land before its message, so it waits here until the message is folded.
    const pendingDeletions = new Map(); // `${topic}|${author}:${ts}` → deleter id
    function adminsOf(topic) {
        const c = convList.find((x) => x.topic === topic);
        return c?.kind === 'group' && isAdminMode(c.group) ? c.group.admins : [];
    }
    function markDeleted(m, by) {
        m.deleted = { by };
        m.text = '';
        m.file = null;
        m.reactions = undefined;
        m.invite = null;
        m.card = null;
        m.replyTo = null;
    }
    function applyDeletion(topic, author, ts, by) {
        if (!deletionAllowed(by, author, adminsOf(topic))) return;
        const m = findMsg(topic, author, ts);
        if (!m) { pendingDeletions.set(`${topic}|${author}:${ts}`, by); return; }
        if (m.deleted) return;
        markDeleted(m, by);
        const list = byTopic.get(topic) ?? [];
        bump(topic, list);
        if (list[list.length - 1] === m) touchMeta(topic, m);
    }
    function settleDeletion(topic, m) {
        const k = `${topic}|${m.author}:${m.server_ts}`;
        const by = pendingDeletions.get(k) ?? m.deletedRaw;
        pendingDeletions.delete(k);
        delete m.deletedRaw;
        if (by && deletionAllowed(by, m.author, adminsOf(topic))) markDeleted(m, by);
    }

    function sysEvents(list) {
        return list.filter((m) => m.sys).map((m) => ({ author: m.author, ts: m.server_ts ?? m.sent_at, sys: m.sys }));
    }

    function applyMsg(topic, author, ts, raw) {
        const val = withEdit(raw, knownEdits.get(`${topic}|${author}:${ts}`));
        // Group key rotation rides a 1:1 message (sentinel `dchat:groupkey:`); consumed here and kept out of the
        // message list since it holds a raw key. The sender is verified in `groups.acceptGroupKey`.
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
            if (existing.deleted) return;
            if (val.deleted) { applyDeletion(topic, author, ts, author); return; }
            existing.text = val.text;
            existing.edited = !!val.edited;
            existing.invite = val.text ? parseInvite(val.text) : null;
            existing.card = val.text ? parseCard(val.text) : null;
            existing.sys = parseSys(val);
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
            sys: parseSys(val),
            deletedRaw: val.deleted ? author : null,
        };
        insertSorted(list, msg);
        track(topic, msg);
        settleDeletion(topic, msg);
        bump(topic, list);
        if (msg.sys) {
            hub.groups.applyLog(topic, sysEvents(list), { author, ts, sys: msg.sys });
            touchMeta(topic, msg);
            return;
        }
        // "Seen" only when the window is active AND the topic is open.
        const seen = author === myId() || !!msg.deleted || focus.isViewing(topic, currentTopic);
        touchMeta(topic, msg, !seen, mentionsMe(msg.text, myId()));
        if (author !== myId()) {
            // Mereka chat kita DULUAN → surface percakapan 1:1 di sidebar.
            hub.contacts.ensureInboundSurfaced(topic, author).catch(() => {});
            if (seen) markThreadRead(selected, list);
            else svc.markDelivered(topic, author, ts).catch(() => {});
        }
    }

    function applyReaction(topic, msgAuthor, msgTs, reactor, emoji) {
        const list = byTopic.get(topic) ?? [];
        const target = findMsg(topic, msgAuthor, msgTs);
        if (!target || target.deleted) return;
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
        if (value === 'read') onRead({ topic, ts, by: reader });
        else if (value === 'delivered') onDelivered({ topic, ts, by: reader });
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
    // Peer back online: queued messages become sent, and file bytes that never arrived are re-pulled
    // (bytes can only be pulled while the sender is online).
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
                const found = findMsg(topic, m.author, Number(m.ts));
                if (found) {
                    const by = m.deleted ? m.author : m.deletedBy;
                    if (by && !found.deleted) applyDeletion(topic, m.author, Number(m.ts), by);
                    else applyEdit(topic, m.author, Number(m.ts), m.editText);
                    continue;
                }
                rememberEdit(topic, m);
                const msg = fromCrdt(m);
                insertSorted(list, msg);
                track(topic, msg);
                changed = true;
            }
            if (changed) {
                settleAll(topic, list);
                bump(topic, list);
                const last = list[list.length - 1];
                if (last) touchMeta(topic, last);
            }
        }
    }

    // — group copy via mailbox: only for members not seen connected —
    const GROUP_RECHECK_MS = 30_000;
    function carryGroup(topic, members, res, value, { recheck = true } = {}) {
        if (!res?.ts || !res?.author) return;
        const others = (members || []).filter((id) => id && id !== myId());
        if (!others.length) return;
        const payload = { topic, author: res.author, ts: res.ts, ...value };
        const mailed = new Set(others.filter((id) => !hub.presence.isPeerConnectedInTopic(topic, id)));
        svc.sendGroupCopy([...mailed], payload);
        if (!recheck) return;
        // Looking connected is not proof of receipt, so members still without a receipt get a copy too.
        setTimeout(() => {
            const m = findMsg(topic, res.author, res.ts);
            const got = new Set([...(m?.deliveredBy ?? []), ...(m?.readBy ?? [])]);
            svc.sendGroupCopy(others.filter((id) => !mailed.has(id) && !got.has(id)), payload);
        }, GROUP_RECHECK_MS);
    }

    function canDelete(m) {
        if (!m || m.sys || m.deleted || m.server_ts == null || m.status === 'failed' || !currentTopic) return false;
        return deletionAllowed(myId(), m.author, adminsOf(currentTopic));
    }
    async function deleteForEveryone(m) {
        if (!canDelete(m)) return false;
        const topic = currentTopic;
        try {
            await svc.deleteMessage(topic, m.author, m.server_ts);
        } catch (_) {
            emitToast({ message: tr('store.deleteMessageFailed'), variant: 'danger' });
            return false;
        }
        applyDeletion(topic, m.author, m.server_ts, myId());
        return true;
    }

    // — aksi kirim (optimistik) —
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
            const conv = selected;
            const res = await svc.send(topic, text, msg.replyTo, isDirect ? selected.peer : null);
            if (res?.ts && msg.server_ts == null) { msg.server_ts = res.ts; track(topic, msg); }
            if (conv?.kind === 'group') {
                const replyTo = msg.replyTo ? { author: msg.replyTo.author, ts: msg.replyTo.ts } : null;
                carryGroup(topic, conv.members, res, { text, replyTo });
            }
            // 1:1 starts 'queued' and becomes 'sent' only on the mailbox 'delivered' event (transport ACK).
            // Groups have no mailbox ACK, so status comes from peer connectivity.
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
            m.text = prevText; // rollback
            bump(currentTopic, byTopic.get(currentTopic) ?? []);
            emitToast({ message: tr('store.editFailed'), variant: 'danger' });
        }
    }

    function toggleReaction(m, emoji) {
        if (!m.server_ts || m.deleted) return; // still 'sending', no server identity yet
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
        if (m?.deleted) return { text: tr('store.previewDeleted'), name: senderName(replyTo.author) };
        return { text: m?.file ? '📎 ' + (m.file.name || tr('store.fileFallback')) : (m ? decodeText(m.text) : null), name: senderName(replyTo.author) };
    }

    // — transfer file / voice (domain) —
    //
    // `queued` (peer offline at send time) is not a failure: the daemon already holds the bytes, the message is
    // still recorded (metadata via doc+mailbox), and the recipient pulls the bytes itself. The toast only informs.
    // Group bytes go to each member over the 1:1 blob path, which already handles offline members and custody.
    async function uploadTo(peers, file) {
        const results = await mapLimit(peers, 3, (p) => svc.sendFile(p, file).then((r) => ({ ok: true, r }), () => ({ ok: false })));
        const ok = results.filter((x) => x.ok && x.r?.id);
        if (!ok.length) throw new Error('upload failed');
        return { id: ok[0].r.id, queued: ok.filter((x) => x.r.queued).length, failed: results.length - ok.length };
    }
    function recipientsOf(conv) {
        if (!conv) return [];
        return conv.kind === 'direct' ? [conv.peer] : conv.members.filter((id) => id !== myId());
    }
    function fileToast(conv, up, kind) {
        if (conv.kind === 'direct') {
            if (up.queued) emitToast({ message: tr(`store.${kind}Queued`, { name: senderName(conv.peer) }) });
            return;
        }
        if (up.failed) emitToast({ message: tr(`store.${kind}GroupFailed`, { count: up.failed }), variant: 'warn' });
        else if (up.queued) emitToast({ message: tr(`store.${kind}GroupQueued`, { count: up.queued }) });
    }
    async function sendBlobMessage(file, meta, kind) {
        const conv = selected;
        const topic = currentTopic;
        const peers = recipientsOf(conv);
        if (!conv || !topic || !peers.length) return;
        try {
            const up = await uploadTo(peers, file);
            const record = { ...meta, id: up.id };
            const res = await svc.sendFileMessage(topic, record, conv.kind === 'direct' ? conv.peer : null);
            if (conv.kind === 'group') carryGroup(topic, conv.members, res, { file: record });
            fileToast(conv, up, kind);
        } catch (_) {
            emitToast({ message: tr(`store.${kind}Failed`), variant: 'danger' });
        }
    }

    async function sendFile(file) {
        if (!file) return;
        await sendBlobMessage(file, { name: file.name, size: file.size, media: mediaKind(file.name, file.type) }, 'file');
    }
    /** Send a card as a normal message; called by contributing packages via `ctx.cards.send`. */
    async function sendCard(peer, card) {
        const conv = convList.find((c) => c.kind === 'direct' && c.peer === peer);
        const topic = conv?.topic ?? (selected?.kind === 'direct' && selected.peer === peer ? currentTopic : null);
        if (!topic) return false;
        await svc.send(topic, encodeCard(card), null, peer);
        return true;
    }

    // Fetched before switching conversation, so a file whose bytes are not on this device leaves the view as it is.
    async function fileForForward(m) {
        const f = m?.file;
        const src = f?.localUrl || (f?.id ? svc.fileUrl(f.id) : '');
        if (!src) return null;
        try {
            const res = await fetch(src);
            if (!res.ok) return null;
            const blob = await res.blob();
            if (!blob.size) return null;
            return new File([blob], f.name || 'file', { type: blob.type || 'application/octet-stream' });
        } catch (_) {
            return null;
        }
    }
    async function sendForwardedFile(file, original) {
        const { id: _id, localUrl: _local, ...meta } = original || {};
        await sendBlobMessage(file, { ...meta, name: file.name, size: file.size }, meta.voice ? 'voice' : 'file');
    }

    async function sendVoice(blob, durationMs) {
        const name = `dchat-voice-${Math.max(0, Math.round(durationMs))}.webm`;
        const file = new File([blob], name, { type: blob.type || 'audio/webm' });
        await sendBlobMessage(file, { name, size: file.size, voice: true, durationMs }, 'voice');
    }

    // — join / open —
    // Register the encryption key BEFORE loading history. 1:1 (ECDH via {peer}); group (keyHex).
    // The daemon keeps topic keys in memory only, so this cache is dropped whenever it comes back online.
    const registeredKeys = new Set();
    let daemonOnline = false;
    let statusUnsub = null;
    async function registerKey(conv) {
        if (conv.kind === 'direct' && conv.peer) {
            const k = `${conv.topic}|peer`;
            if (registeredKeys.has(k)) return;
            try { await svc.setDocKey(conv.topic, { peer: conv.peer }); registeredKeys.add(k); } catch (_) { /* retried later */ }
        } else if (conv.kind === 'group') {
            const keys = groupKeys(conv.group || {});
            if (keys.length && keys.every((k) => registeredKeys.has(`${conv.topic}|${k.hex}`))) return;
            // Every key the group has used, oldest to newest: the kernel encrypts with the last one registered
            // and tries the rest when decrypting, so pre-rotation messages stay readable.
            // One missing key re-registers the whole list, oldest first, so the newest stays the encrypting key.
            for (const k of [...keys].reverse()) {
                try { await svc.setDocKey(conv.topic, { keyHex: k.hex }); registeredKeys.add(`${conv.topic}|${k.hex}`); } catch (_) { /* retried later */ }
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
            // A rotation that arrived while the browser was closed was already folded into the doc by the headless
            // listener; it is consumed here and filtered out of the message list.
            const loaded = [];
            for (const m of hist) {
                const rotation = m?.text ? parseGroupKey(m.text) : null;
                if (rotation) {
                    if (m.author !== myId()) hub.groups.acceptGroupKey(rotation, m.author);
                    continue;
                }
                rememberEdit(conv.topic, m);
                loaded.push(fromCrdt(m));
            }
            if (conv.kind === 'group') hub.groups.applyLog(conv.topic, sysEvents(loaded));
            settleAll(conv.topic, loaded);
            setList(conv.topic, loaded);
            restoreUnread(conv.topic, loaded);
        } catch (_) { if (!byTopic.has(conv.topic)) setList(conv.topic, []); }
    }
    // Unread lives in memory only, so it is rebuilt from my own `read` receipts each time the history loads.
    function restoreUnread(topic, list) {
        if (focus.isViewing(topic, currentTopic)) return;
        const unread = list.filter((m) => m.author !== myId() && m.readByMe === false && !m.sys && !m.deleted);
        const prev = metaNow()[topic] || {};
        writeMeta(topic, {
            ...prev,
            unread: unread.length,
            mentioned: unread.some((m) => mentionsMe(m.text, myId())),
        });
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
        await registerKey(conv); // idempotent: retries if the initial join could not register (key not synced yet)
        // Fix the decrypt race (late-joining group): messages folded before the key was registered become empty
        // bubbles. Runs only when a non-self message has neither text nor file.
        const cur = byTopic.get(conv.topic) ?? [];
        if (cur.some((m) => m.author !== myId() && !m.text && !m.file)) {
            try {
                const hist = (await svc.crdtHistory(conv.topic)).map(fromCrdt);
                const pending = cur.filter((m) => m._pending && !m._echoed);
                const merged = [...hist, ...pending].sort((a, b) => orderTs(a) - orderTs(b));
                settleAll(conv.topic, merged);
                setList(conv.topic, merged);
            } catch (_) { /* pakai byTopic yang ada */ }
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
        // `joined` is cleared too because svc.forgetDoc drops the gossip subscription in the daemon;
        // `ensureJoined` must join again if the same contact writes again.
        joined.delete(conv.topic);
        if (selectedId === conv.id) { selectedId = null; currentTopic = null; messages = []; }
    }
    // Called by the view after contacts.removeContact / groups.removeGroupLocal.
    function closeIfActive(conv) { afterRemove(conv); }

    // — flag muted (localStorage per identitas) —
    function loadFlags() {
        const id = myId();
        try {
            const raw = localStorage.getItem('dchatv2.flags.' + id);
            if (raw != null) return JSON.parse(raw) || {};
        } catch (_) {}
        // Seed once from the `dchat.flags.*` key; only `muted` is carried over.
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
        statusUnsub = svc.status?.subscribe?.((st) => {
            const online = !!st?.online;
            if (online && !daemonOnline) registeredKeys.clear();
            daemonOnline = online;
        }) ?? null;
        joinAllKnown();       // background
        surfaceOfflineDocs(); // background
    }

    function stop() { statusUnsub?.(); statusUnsub = null; }

    // Called by the view before open to set the selected conversation.
    function setSelected(id, topic) { selectedId = id; currentTopic = topic; }

    return {
        get convMeta() { return convMeta; },
        get convFlags() { return convFlags; },
        get messages() { return messages; },
        get currentTopic() { return currentTopic; },
        get selectedId() { return selectedId; },
        get convList() { return convList; },
        get selected() { return selected; },
        filterConversations, searchMessages, tabCounts, threadRows, mentionCandidatesFor,
        senderName, reactionChips, messageInfo, resolveQuote, mediaSrc, blobStatus, ensureBlob, retryBlob,
        // event handlers (di-wire orchestrator)
        onChange, onPresence, onMailboxDelivered, onFile, onFileProgress, onResync,
        open, deliver, retry, editMessage, canDelete, deleteForEveryone, toggleReaction, sendFile, sendVoice, sendCard, fileForForward, sendForwardedFile,
        joinAllKnown, ensureJoined, ensureJoinedTopic, surfaceOfflineDocs, flushRead,
        toggleMute, closeIfActive, boot, stop, setSelected, refreshCardPreviews, carryGroup,
    };
}
