// stores/conversations.svelte.js — MESIN PERCAKAPAN DChat (runes): daftar percakapan +
// thread aktif + receipt/status + aksi kirim/edit/reaksi/file. Ini bagian paling sensitif
// (LWW CRDT, status jujur ala P2P) → logika di-port faithful dari legacy; hanya fitur yang
// dibuang (arsip/favorit/starred) yang dihapus. Kernel P2P buta-domain: bentuk pesan/edit/
// reaksi/receipt = konvensi key doc (lihat service.js).
//
// deps: { svc, focus, toast, hub } — hub.identity.myId, hub.contacts (contacts/known/topic/
// ensureInboundSurfaced/senderName), hub.groups.groups, hub.presence (reachability).

import { sameDay, fmtDayLabel } from '../lib/time.js';
import { shortId, uuid } from '../lib/format.js';
import { parseInvite } from '../lib/invites.js';
import { cardPreview, encodeCard, parseCard } from '../lib/card.js';
import { labelFor, ownerOf } from '@dlabsos/kernel/lib/cardRegistry.js';
import { tSync } from '@dlabsos/i18n';
import { parseGroupKey } from '../lib/groupkeys.js';
import { groupKeys } from '../lib/groups.js';
import { mentionsMe } from '../lib/mentions.js';
import { mediaKind } from '../lib/media.js';
import { createBlobTracker } from '../lib/blobs.js';
import { isLockedValue } from '../lib/crypto.js';
import { windowMessages } from '../lib/window.js';
import { msgKey, insertSorted, indexList, findOwnEcho, orderTs } from '../lib/thread.js';

// Urutan status tak boleh mundur: 'read' > 'delivered' > 'sent'/'queued' > 'sending'.
// 'failed' dikunci (biarkan user retry).
const STATUS_RANK = { sending: 0, queued: 1, sent: 2, delivered: 3, read: 4 };
// Pesan sudah "ter-broadcast" (aman pakai sent_at sbg proxy server_ts) = rank ≥ 'sent'.
const broadcastReady = (m) => (STATUS_RANK[m?.status] ?? 0) >= STATUS_RANK.sent;

export function createConversationsStore({ svc, focus, toast, hub }) {
    const emitToast = (m) => toast?.(m);
    const myId = () => hub.identity.myId;

    // — STATE —
    let convMeta = $state({});        // topic → { text, ts, author, unread, mentioned }
    let convFlags = $state({});       // conv.id → { muted } (arsip/favorit DIBUANG)
    let selectedId = $state(null);    // id conversation aktif (c<id>/g<id>)
    let currentTopic = $state(null);
    let messages = $state([]);        // thread aktif (turunan byTopic[currentTopic])
    let blobState = $state({});       // blob-id → undefined|'pending'|'ready'|'missing'

    // Non-reaktif.
    const byTopic = new Map();
    const idxByTopic = new Map();     // topic → Map(`author:server_ts` → message)
    // Tarik/tandai byte berkas — logikanya di lib/blobs.js (murni, bisa di-test node --test).
    // Peta status DIGANTI (bukan dimutasi) supaya MessageBubble (legacy-mode) ikut render
    // ulang saat byte mendarat/gagal — sama idiomnya dengan convMeta/convFlags di atas.
    const blobs = createBlobTracker({
        svc,
        getState: () => blobState,
        setState: (next) => { blobState = next; },
        messages: () => byTopic.values(),
    });
    const { mediaSrc, blobStatus, ensureBlob, retryBlob } = blobs;
    // topic → join promise, so a send right after a join waits for the join and its key registration.
    const joined = new Map();
    const lastReadSent = {};          // `${topic}:${author}` → ts tertinggi yg sudah di-ack

    // — DERIVASI —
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

    // Daftar percakapan terfilter. tab: 'all' | 'unread' | 'groups' (favorit & arsip dibuang).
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
    // Baris thread = pemisah hari + pesan (grup beruntun) + jumlah cocok pencarian.
    //
    // `shown` membatasi berapa pesan TERAKHIR yang jadi baris (lihat lib/window.js). Jendelanya
    // dipasang pada daftar PESAN, bukan pada baris jadi: memotong baris berarti bisa memenggal
    // pemisah hari dari pesan miliknya. Dengan dipotong lebih dulu, pesan pertama yang terlihat
    // otomatis dapat pemisah hari dan `groupStart`-nya benar (pendahulunya memang tak ada di
    // layar). `matchCount` tetap dihitung dari SELURUH yang cocok — angka hasil pencarian tak
    // boleh ikut menyusut cuma karena yang dirender dibatasi.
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
                out.push({ type: 'day', id: 'd' + m.id, label: fmtDayLabel(m.sent_at) });
                lastDay = m.sent_at;
            }
            const prev = list[i - 1];
            const groupStart = !prev || prev.author !== m.author || !sameDay(prev.sent_at, m.sent_at) || m.sent_at - prev.sent_at > 60000;
            out.push({ type: 'msg', id: m.id, m, groupStart });
        }
        return { rows: out, matchCount: semua.length, hiddenCount: w.hiddenCount, hasOlder: w.hasOlder };
    }
    // Kandidat mention (grup): anggota (kecuali diri) yg namanya cocok query setelah '@'.
    function mentionCandidatesFor(query) {
        if (!selected || selected.kind !== 'group') return [];
        const q = (query || '').toLowerCase();
        return (selected.members || [])
            .filter((id) => id !== myId())
            .map((id) => ({ id, name: senderName(id) }))
            .filter((c) => c.name.toLowerCase().includes(q));
    }

    function senderName(id) { return hub.contacts.senderName(id); }

    // — mutasi thread —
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
                : m.invite ? '📨 Undangan grup: ' + m.invite.title
                : m.file
                ? (m.file.voice ? '🎙 Pesan suara'
                    : m.file.media === 'image' ? '🖼 Foto'
                    : m.file.media === 'video' ? '🎬 Video'
                    : '📎 ' + (m.file.name || 'Berkas'))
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

    // Record hasil fold doc CRDT (svc.crdtHistory) → bentuk pesan UI.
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

    // — receipt (delivered/read, event nyata daemon) —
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
            // 'read' kumulatif. Fallback ke sent_at HANYA utk pesan yang sudah ter-broadcast
            // (rank ≥ 'sent') tapi server_ts belum ter-set.
            const mts = m.server_ts ?? (broadcastReady(m) ? m.sent_at : undefined);
            if (mts != null && mts <= evt.ts) { m.status = newStatus; changed = true; }
        }
        if (changed) bump(evt.topic, list);
    }

    // Read receipt sadar-siapa (rasio baca grup): 'read' biru HANYA kalau SEMUA anggota lain
    // baca; partial tetap 'delivered' + "Dibaca N/M". Menyatukan 1:1 & grup.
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

    // Baris "siapa sudah baca" (popover rasio grup).
    function readerRows(m) {
        if (!selected || selected.kind !== 'group') return [];
        const readBy = m.readBy || new Set();
        return selected.members
            .filter((id) => id !== myId())
            .map((id) => ({ id, name: senderName(id), read: readBy.has(id) }))
            .sort((a, b) => (a.read === b.read ? 0 : a.read ? -1 : 1));
    }

    // Tandai "read" ke penulis tiap pesan masuk belum-dibaca — satu dial per (topic,penulis).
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

    // Dipanggil focus store saat blur→fokus: tandai dibaca percakapan yang terbuka.
    function flushRead() {
        if (!focus.windowActive || !currentTopic) return;
        const conv = convList.find((c) => c.topic === currentTopic);
        if (!conv) return;
        const list = byTopic.get(currentTopic) ?? [];
        clearUnread(currentTopic);
        markThreadRead(conv, list);
    }

    // — event masuk (perubahan doc CRDT) — SATU jalur, dirutekan by prefix key.
    function onChange(evt) {
        const { topic, key, value } = evt;
        if (key.startsWith('msg:')) {
            if (value == null) return; // pesan chat tak dihapus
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
        // Rotasi kunci grup datang menumpang pesan 1:1 (sentinel `dchat:groupkey:`). Ia
        // DIKONSUMSI di sini dan tak pernah masuk daftar pesan: isinya kunci mentah, tak ada
        // gunanya dibaca manusia, dan menampilkannya justru membocorkan kunci ke bahu orang
        // yang menengok layar. Verifikasi pengirim ada di `groups.acceptGroupKey`.
        const rotasi = val?.text ? parseGroupKey(val.text) : null;
        if (rotasi) {
            if (author !== myId()) hub.groups.acceptGroupKey(rotasi, author);
            return;
        }
        const list = byTopic.get(topic) ?? [];
        // Pesan sudah ada (edit LWW / duplikat sync) → update in-place.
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
        // JUJUR: "dilihat" hanya kalau window aktif DAN topic terbuka.
        const seen = author === myId() || focus.isViewing(topic, currentTopic);
        touchMeta(topic, msg, !seen, mentionsMe(msg.text, myId()));
        if (author !== myId()) {
            // Mereka chat kita DULUAN → surface percakapan 1:1 di sidebar (analog startDirect).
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
    // ACK transport 1:1: event 'delivered' mailbox (topic `mailbox:dchat:{author}:{ts}`) →
    // naikkan status pesan KITA dari 'queued' → 'sent'.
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
    // Peer balik online → resolve pesan queued jadi sent (status ANTARA cepat; ACK nyata nyusul)
    // + tarik ulang byte file yang belum sampai. Byte hanya bisa ditarik saat PENGIRIM online,
    // jadi ini momen yang tepat; tanpa ini satu-satunya jalan adalah tombol "coba lagi" manual.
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
    // Daemon 'resync' (SSE tertinggal) → muat ulang tiap topic ter-join dari CRDT (dedup).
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

    // — aksi kirim (optimistik + jujur) —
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
            // Status JUJUR: 1:1 mulai 'queued', naik 'sent' HANYA saat event 'delivered' mailbox
            // (ACK transport nyata). Grup tak punya mailbox/ACK → heuristik konektivitas lama.
            msg.status = isDirect ? 'queued' : (peerOnline ? 'sent' : 'queued');
        } catch (_) {
            msg.status = 'failed';
            emitToast({ message: 'Pesan gagal terkirim — ketuk ⟳ untuk kirim ulang', variant: 'danger' });
        }
        bump(topic, list);
    }
    function retry(m) { if (currentTopic) deliver(currentTopic, m.text, m, m.replyTo); }

    async function editMessage(m, text) {
        if (!m || !currentTopic) return;
        const prevText = m.text;
        m.text = text; m.edited = true; // optimistik
        bump(currentTopic, byTopic.get(currentTopic) ?? []);
        try {
            await svc.editMessage(currentTopic, m.server_ts, text);
        } catch (_) {
            m.text = prevText; // rollback jujur
            bump(currentTopic, byTopic.get(currentTopic) ?? []);
            emitToast({ message: 'Gagal menyimpan edit', variant: 'danger' });
        }
    }

    function toggleReaction(m, emoji) {
        if (!m.server_ts) return; // masih 'sending', belum ada identitas server
        if (!m.reactions) m.reactions = {};
        const prev = m.reactions[myId()];
        const op = prev === emoji ? 'remove' : 'add';
        if (op === 'remove') delete m.reactions[myId()]; else m.reactions[myId()] = emoji;
        bump(currentTopic, byTopic.get(currentTopic) ?? []);
        svc.react(currentTopic, m.author, m.server_ts, emoji, op).catch(() => {
            if (prev === undefined) delete m.reactions[myId()]; else m.reactions[myId()] = prev;
            bump(currentTopic, byTopic.get(currentTopic) ?? []);
            emitToast({ message: 'Gagal mengirim reaksi', variant: 'danger' });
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

    // Teks kutipan utk preview bubble.
    function resolveQuote(replyTo, decodeText) {
        if (!replyTo) return null;
        const m = messages.find((x) => x.author === replyTo.author && x.server_ts === replyTo.ts);
        return { text: m?.file ? '📎 ' + (m.file.name || 'Berkas') : (m ? decodeText(m.text) : null), name: senderName(replyTo.author) };
    }

    // — transfer file / voice (domain) —
    //
    // `queued` (peer offline saat kirim) BUKAN kegagalan: daemon sudah menyimpan byte + memberi
    // id, jadi pesannya tetap dicatat (metadata mengalir lewat dual-carry doc+mailbox) dan
    // penerima menarik byte-nya sendiri begitu kita online. Toast cuma mengabari, bukan menuduh
    // gagal.
    async function sendFile(file) {
        if (!file || !selected || selected.kind !== 'direct') return;
        const media = mediaKind(file.name, file.type);
        const peerName = senderName(selected.peer);
        try {
            const res = await svc.sendFile(selected.peer, file);
            await svc.sendFileMessage(currentTopic, { name: file.name, size: file.size, id: res?.id, media }, selected.peer);
            if (res?.queued) emitToast({ message: `Berkas menunggu ${peerName} online — pesannya sudah tercatat.` });
        } catch (_) {
            emitToast({ message: 'Gagal mengirim file', variant: 'danger' });
        }
    }
    /**
     * Kirim kartu sebagai pesan biasa. Dipanggil paket penyumbang lewat `ctx.cards.send`,
     * jadi ia tak pernah menyentuh topic maupun doc milik percakapan ini.
     */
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
            if (res?.queued) emitToast({ message: `Pesan suara menunggu ${peerName} online — pesannya sudah tercatat.` });
        } catch (_) {
            emitToast({ message: 'Gagal mengirim pesan suara', variant: 'danger' });
        }
    }

    // — join / open —
    // Daftarkan kunci enkripsi SEBELUM muat riwayat. 1:1 (ECDH via {peer}); grup (keyHex).
    async function registerKey(conv) {
        if (conv.kind === 'direct' && conv.peer) {
            try { await svc.setDocKey(conv.topic, { peer: conv.peer }); } catch (_) { /* menyusul */ }
        } else if (conv.kind === 'group') {
            // SEMUA kunci yang pernah dipakai grup ini, urut paling lama → paling baru. Kernel
            // menaruh yang terakhir didaftarkan di depan dan memakainya untuk mengenkripsi,
            // sambil tetap mencoba sisanya saat mendekripsi — itulah yang membuat pesan sebelum
            // rotasi tetap terbaca alih-alih jadi deretan `dlenc1:`.
            for (const k of [...groupKeys(conv.group || {})].reverse()) {
                try { await svc.setDocKey(conv.topic, { keyHex: k.hex }); } catch (_) { /* menyusul */ }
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
            // Rotasi kunci yang datang saat browser tutup ikut terfold ke doc oleh listener
            // headless, jadi riwayat bisa memuatnya. Konsumsi di sini — kalau tidak, kunci baru
            // baru terpasang saat pesan rotasi BERIKUTNYA datang, dan sampai itu terjadi pesan
            // grup terbaru tampil sebagai `dlenc1:`. Sekaligus disaring dari daftar pesan.
            const pesan = [];
            for (const m of hist) {
                const rotasi = m?.text ? parseGroupKey(m.text) : null;
                if (rotasi) {
                    if (m.author !== myId()) hub.groups.acceptGroupKey(rotasi, m.author);
                    continue;
                }
                pesan.push(fromCrdt(m));
            }
            setList(conv.topic, pesan);
        } catch (_) { if (!byTopic.has(conv.topic)) setList(conv.topic, []); }
    }
    // Join topic mentah (dipakai groups.inviteToGroup utk topic 1:1 pengundang↔peserta).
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

    // Surface percakapan 1:1 yang pesannya di-fold ke doc saat app TERTUTUP tapi topic-nya belum
    // pernah di-join FE. Enumerasi topic ber-entri via listDocs (buta-domain), verifikasi positif
    // (topic === topicFor(myId, author)) menjamin hanya 1:1 sejati yang di-surface.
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
        await registerKey(conv); // idempoten — kalau join awal gagal register (key belum sync)
        // REPAIR race dekripsi (grup late-join): pesan bisa ter-fold saat kunci belum ke-register
        // → bubble kosong. Digating oleh "ada pesan non-self ber-teks kosong (bukan file)".
        const cur = byTopic.get(conv.topic) ?? [];
        if (cur.some((m) => m.author !== myId() && !m.text && !m.file)) {
            try {
                const hist = (await svc.crdtHistory(conv.topic)).map(fromCrdt);
                const pending = cur.filter((m) => m._pending && !m._echoed);
                setList(conv.topic, [...hist, ...pending].sort((a, b) => orderTs(a) - orderTs(b)));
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
        // `joined` WAJIB ikut dibersihkan sejak riwayatnya benar-benar dihapus (svc.forgetDoc
        // mencabut langganan gossip di daemon). Kalau tidak, `ensureJoined` akan pulang
        // seketika saat kontak yang sama menyapa lagi — FE mengira masih tergabung, daemon
        // sudah tidak — dan percakapan barunya diam total tanpa satu pun error.
        joined.delete(conv.topic);
        if (selectedId === conv.id) { selectedId = null; currentTopic = null; messages = []; }
    }
    // Dipanggil view setelah contacts.removeContact / groups.removeGroupLocal.
    function closeIfActive(conv) { afterRemove(conv); }

    // — flag muted (localStorage per identitas; arsip/favorit DIBUANG) —
    function loadFlags() {
        const id = myId();
        try {
            const raw = localStorage.getItem('dchatv2.flags.' + id);
            if (raw != null) return JSON.parse(raw) || {};
        } catch (_) {}
        // Seed sekali dari key `dchat.flags.*` lama — pertahankan HANYA `muted`.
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

    // — bootstrap (dipanggil orchestrator setelah identity/contacts/groups siap) —
    function boot() {
        convFlags = loadFlags();
        joinAllKnown();       // background
        surfaceOfflineDocs(); // background
    }

    // Reset UI thread saat select (dipanggil view sebelum open) — clear pesan optimistik nihil.
    function setSelected(id, topic) { selectedId = id; currentTopic = topic; }

    return {
        get convMeta() { return convMeta; },
        get convFlags() { return convFlags; },
        get messages() { return messages; },
        get currentTopic() { return currentTopic; },
        get selectedId() { return selectedId; },
        get convList() { return convList; },
        get selected() { return selected; },
        // derivasi view
        filterConversations, tabCounts, threadRows, mentionCandidatesFor,
        senderName, reactionChips, readerRows, resolveQuote, mediaSrc, blobStatus, ensureBlob, retryBlob,
        // event handlers (di-wire orchestrator)
        onChange, onPresence, onMailboxDelivered, onFile, onFileProgress, onResync,
        // aksi
        open, deliver, retry, editMessage, toggleReaction, sendFile, sendVoice, sendCard,
        joinAllKnown, ensureJoined, ensureJoinedTopic, surfaceOfflineDocs, flushRead,
        toggleMute, closeIfActive, boot, setSelected, refreshCardPreviews,
    };
}
