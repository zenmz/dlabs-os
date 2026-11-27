// stores/view.svelte.js — ephemeral UI state + DChat interaction orchestration (runes), shared with
// components via context (useDchat). Covers draft/reply/edit/mention/record/scroll/call/viewer/search
// plus the UI seam to the domain (hub.*) and side channels (svc.signal, ctx.ui.*).
//
// deps: { hub, svc, ctx, focus, ComposeDialog, SettingsDialog, RenameContactDialog, DocumentDialog, AddMembersDialog, RenameGroupDialog }.

import { tick } from 'svelte';
import { MENTION_RE, encodeMentions as _encodeMentions, decodeMentions as _decodeMentions, renderMentionParts as _renderMentionParts } from '../lib/mentions.js';
import PipCall from '../components/PipCall.svelte';
import ForwardDialog from '../components/ForwardDialog.svelte';
import { composerKeydown } from '@dlabsos/kernel/lib/formKeys.js';
import { docPreviewKind, recordSupportReason, mediaBlockedMessage, desktopPrivacyPane, openPrivacySettings } from '../lib/media.js';
import { WINDOW_STEP } from '../lib/window.js';
import { draftKey, readDrafts, withDraft } from '../lib/drafts.js';
import { fileToAvatar } from '../lib/avatar.js';
import { tSync } from '@dlabsos/i18n';

const tr = (key, params) => tSync(key, params, 'dchat');

export const QUICK_REACTIONS = ['❤️', '👍', '😂', '😮', '😢', '🙏'];
const SLUG = 'dchat';

export function createViewStore({ hub, svc, ctx, focus, ComposeDialog, SettingsDialog, RenameContactDialog, DocumentDialog, AddMembersDialog, RenameGroupDialog }) {
    const toast = (m) => ctx?.ui?.toast?.(m);
    const contacts = () => hub.contacts;
    const conv = () => hub.conversations;
    const myId = () => hub.identity.myId;

    let draft = $state('');
    let newId = $state(''), addError = $state('');
    let nearby = $state([]), nearbyLoading = $state(false);
    let searchQuery = $state(''), searchResult = $state(null), searchError = $state('');
    let dirQuery = $state(''), dirResults = $state([]), dirLoading = $state(false);
    let dirSearched = $state(false);
    // `dirSearched` tells "never searched" apart from "searched, zero results".
    let search = $state('');
    let filterTab = $state('all'); // 'all' | 'unread' | 'groups'
    let replyingTo = $state(null);
    let editingMsg = $state(null);
    let reactBarFor = $state(null);
    let readersFor = $state(null);
    let mentionOpen = $state(false), mentionQuery = $state(''), mentionIndex = $state(0);
    let mentionAnchor = 0, draftMentions = $state([]);
    let atBottom = $state(true);
    let call = $state(null), viewer = $state(null), uploading = $state(false);
    let remoteStream = $state(null);
    let callMinimized = $state(false);
    let windowInactive = false;
    let dismissIncomingToast = null;
    let dragOver = $state(false), emojiOpen = $state(false);
    let chatSearchOpen = $state(false), chatQuery = $state('');
    let recording = $state(false), recSeconds = $state(0);
    // How many LAST messages enter the DOM; the full history stays in memory (see lib/window.js).
    let shownCount = $state(WINDOW_STEP);
    let loadingOlder = false;   // guard re-entrancy: event scroll berulang selama `tick` ditunggu

    let scrollEl = null, composerEl = null;
    let drafts = null, draftsOwner = null, draftSaveTimer = null;
    let recTimer = null, mediaRecorder = null, recChunks = [], recStream = null, recStartMs = 0;

    const encodeMentions = (text) => _encodeMentions(text, draftMentions);
    const decodeMentions = (text) => _decodeMentions(text, contacts().senderName);
    const renderMentionParts = (text) => _renderMentionParts(text, myId());

    function scrollToBottom() { if (scrollEl) scrollEl.scrollTop = scrollEl.scrollHeight; }
    function onThreadScroll() {
        if (!scrollEl) return;
        atBottom = scrollEl.scrollHeight - scrollEl.scrollTop - scrollEl.clientHeight < 120;
        // `!atBottom` prevents repeated load-older when the window fits entirely in the viewport (scrollTop is always 0).
        if (!atBottom && scrollEl.scrollTop < 240) loadOlder();
    }
    function jumpToBottom() { atBottom = true; scrollToBottom(); }
    /** Switching conversation or toggling search: the window starts over. */
    function resetWindow() { shownCount = WINDOW_STEP; loadingOlder = false; }
    /** Grow the window one step into the past; the scroll position is kept so the message being read does not shift. */
    async function loadOlder() {
        if (loadingOlder || !scrollEl) return;
        if (!conv().threadRows(chatSearchOpen, chatQuery, shownCount).hasOlder) return;
        loadingOlder = true;
        const tinggiSebelum = scrollEl.scrollHeight;
        const atasSebelum = scrollEl.scrollTop;
        shownCount += WINDOW_STEP;
        await tick();
        if (scrollEl) scrollEl.scrollTop = atasSebelum + (scrollEl.scrollHeight - tinggiSebelum);
        loadingOlder = false;
    }

    function onCallSignal(evt) {
        const d = evt?.data || {};
        if (d.t !== 'offer') return;
        if (call) { svc.signal(evt.from, { t: 'reject' }).catch(() => {}); return; }
        const kind = d.kind === 'screen' ? 'screen' : d.kind === 'voice' ? 'voice' : 'camera';
        call = { peer: evt.from, mode: 'callee', offer: d, kind };
        if (!focus?.windowActive) {
            const label = kind === 'screen' ? tr('store.callScreen') : kind === 'voice' ? tr('store.callVoice') : tr('store.callVideo');
            dismissIncomingToast = ctx?.ui?.toast?.({
                title: tr('store.callIncoming'),
                message: `${contacts().senderName(evt.from)} ${label}`,
                variant: 'info',
                duration: 30000,
                action: { label: tr('store.open'), onClick: () => ctx?.openWindow?.({ pluginSlug: SLUG }) },
            });
        }
    }
    function startCall(kind) {
        const s = conv().selected;
        if (!s || s.kind !== 'direct') return;
        call = { peer: s.peer, mode: 'caller', kind };
    }
    function endCall() {
        call = null;
        remoteStream = null;
        callMinimized = false;
        hidePip();
        dismissIncomingToast?.();
        dismissIncomingToast = null;
    }
    function closeViewer() { viewer = null; }

    function setRemoteStream(stream) {
        remoteStream = stream;
        if (stream) {
            dismissIncomingToast?.(); dismissIncomingToast = null;
        }
        syncPip();
    }
    // A minimized voice call already shows its strip in the window, so the floating PiP is only for video then.
    function wantPip() {
        if (!call || !remoteStream) return false;
        return windowInactive || (callMinimized && call.kind !== 'voice');
    }
    function syncPip() {
        if (!wantPip()) { hidePip(); return; }
        ctx?.ui?.pip?.show(PipCall, {
            stream: remoteStream, peerName: contacts().senderName(call.peer), voice: call.kind === 'voice',
            onHangup: endCall, onExpand: expandCall,
        });
    }
    function hidePip() { ctx?.ui?.pip?.hide(); }
    function minimizeCall() { if (call) { callMinimized = true; syncPip(); } }
    function expandCall() { callMinimized = false; syncPip(); }
    function onWindowBlurred() { windowInactive = true; syncPip(); }
    function onWindowFocused() {
        windowInactive = false;
        syncPip();
        dismissIncomingToast?.(); dismissIncomingToast = null;
    }

    function allDrafts() {
        if (!drafts || draftsOwner !== myId()) {
            draftsOwner = myId();
            drafts = readDrafts(globalThis.localStorage, draftKey(draftsOwner));
        }
        return drafts;
    }
    function persistDrafts() {
        clearTimeout(draftSaveTimer);
        draftSaveTimer = null;
        if (!drafts || !draftsOwner) return;
        try { localStorage.setItem(draftKey(draftsOwner), JSON.stringify(drafts)); } catch (_) {}
    }
    // Edit mode borrows the composer, so its text must not overwrite the conversation's real draft.
    function rememberDraft() {
        const id = conv().selectedId;
        if (!id || editingMsg || !myId()) return;
        drafts = withDraft(allDrafts(), id, draft, draftMentions);
        clearTimeout(draftSaveTimer);
        draftSaveTimer = setTimeout(persistDrafts, 400);
    }
    function restoreDraft(id) {
        const saved = id && myId() ? allDrafts()[id] : null;
        draft = saved?.text || '';
        draftMentions = saved?.mentions || [];
    }

    async function selectConversation(c) {
        replyingTo = null; editingMsg = null; reactBarFor = null; readersFor = null;
        mentionOpen = false;
        restoreDraft(c.id);
        if (recording) cancelRecording();
        atBottom = true;
        resetWindow();
        await conv().open(c);
        await tick();
        scrollToBottom();
    }

    async function sendMsg() {
        const raw = draft.trim();
        if (!raw || !conv().currentTopic) return;
        const text = encodeMentions(raw);
        if (editingMsg) {
            const m = editingMsg;
            editingMsg = null; mentionOpen = false;
            restoreDraft(conv().selectedId);
            await conv().editMessage(m, text);
            return;
        }
        draft = ''; emojiOpen = false; mentionOpen = false; draftMentions = [];
        rememberDraft();
        const replyTo = replyingTo ? { author: replyingTo.author, ts: replyingTo.server_ts } : null;
        replyingTo = null;
        atBottom = true;
        await conv().deliver(conv().currentTopic, text, null, replyTo);
    }
    function startReply(m) { if (m.file || m.deleted) return; replyingTo = m; editingMsg = null; }
    function cancelReply() { replyingTo = null; }
    function startEdit(m) {
        if (m.author !== myId() || m.file || m.deleted) return;
        editingMsg = m; replyingTo = null;
        draftMentions = [];
        MENTION_RE.lastIndex = 0;
        let mm;
        while ((mm = MENTION_RE.exec(m.text || ''))) {
            const id = mm[1];
            if (!draftMentions.some((x) => x.id === id)) draftMentions = [...draftMentions, { id, name: contacts().senderName(id) }];
        }
        draft = decodeMentions(m.text);
    }
    function cancelEdit() { editingMsg = null; restoreDraft(conv().selectedId); }

    function toggleReactBar(id) { reactBarFor = reactBarFor === id ? null : id; }
    function reactAndClose(m, emoji) { conv().toggleReaction(m, emoji); reactBarFor = null; }
    function toggleReaders(id) { readersFor = readersFor === id ? null : id; }

    async function doSendFile(file) {
        if (!file) return;
        uploading = true;
        try { await conv().sendFile(file); } finally { uploading = false; }
    }
    async function doSendVoice(blob, durationMs) {
        uploading = true;
        try { await conv().sendVoice(blob, durationMs); } finally { uploading = false; }
    }
    function onDrop(e) {
        e.preventDefault(); dragOver = false;
        if (!conv().selected) return;
        const f = e.dataTransfer?.files?.[0];
        if (f) doSendFile(f);
    }
    function openViewer(m) {
        const media = conv().messages.filter((x) => x.file?.media);
        const items = media.map((x) => ({ src: conv().mediaSrc(x.file), kind: x.file.media, name: x.file.name }));
        const index = Math.max(0, media.findIndex((x) => x.id === m.id));
        viewer = { items, index };
    }

    async function startRecording() {
        if (recording || !conv().selected) return;
        // The insecure context is checked before calling because `navigator.mediaDevices` can be undefined.
        const reason = recordSupportReason(tr);
        if (reason) { toast({ message: reason, variant: 'danger' }); return; }
        try {
            recStream = await navigator.mediaDevices.getUserMedia({ audio: true });
        } catch (_) {
            const pane = desktopPrivacyPane('voice');
            toast({
                message: mediaBlockedMessage(tr, 'store.micBlocked', 'store.micBlockedDesktop'),
                variant: 'danger',
                action: pane ? { label: tr('ui.call.openSettings'), onClick: () => openPrivacySettings(pane) } : undefined,
            });
            return;
        }
        recChunks = [];
        try {
            mediaRecorder = new MediaRecorder(recStream);
            mediaRecorder.ondataavailable = (e) => { if (e.data?.size) recChunks.push(e.data); };
            mediaRecorder.start();
        } catch (_) {
            stopRecTracks(); mediaRecorder = null;
            toast({ message: tr('store.recordUnsupported'), variant: 'danger' });
            return;
        }
        recording = true; recSeconds = 0; recStartMs = Date.now();
        recTimer = setInterval(() => (recSeconds += 1), 1000);
    }
    function stopRecTracks() {
        clearInterval(recTimer); recTimer = null;
        try { recStream?.getTracks().forEach((t) => t.stop()); } catch (_) {}
        recStream = null;
    }
    function finishRecording() {
        if (!recording || !mediaRecorder) return;
        const durationMs = Date.now() - recStartMs;
        mediaRecorder.onstop = () => {
            const blob = new Blob(recChunks, { type: mediaRecorder.mimeType || 'audio/webm' });
            recChunks = [];
            if (blob.size > 0 && durationMs >= 500) doSendVoice(blob, durationMs);
            else toast({ message: tr('store.recordTooShort'), variant: 'warn' });
        };
        try { mediaRecorder.stop(); } catch (_) {}
        recording = false; stopRecTracks();
    }
    function cancelRecording() {
        if (!mediaRecorder) { recording = false; stopRecTracks(); return; }
        mediaRecorder.onstop = () => { recChunks = []; };
        try { mediaRecorder.stop(); } catch (_) {}
        recording = false; stopRecTracks();
    }

    function addEmoji(detail) { draft = (draft || '') + detail; rememberDraft(); }
    function onComposerInput(e) { composerEl = e.target; updateMentionState(e.target); }
    function updateMentionState(el) {
        if (conv().selected?.kind !== 'group' || !el) { mentionOpen = false; return; }
        const val = el.value ?? draft;
        const pos = el.selectionStart ?? val.length;
        const upto = val.slice(0, pos);
        const m = /(?:^|\s)@([^\s@]*)$/.exec(upto);
        if (m) { mentionAnchor = pos - m[1].length - 1; mentionQuery = m[1]; mentionIndex = 0; mentionOpen = true; }
        else mentionOpen = false;
    }
    async function pickMention(c) {
        const before = draft.slice(0, mentionAnchor);
        const after = draft.slice(mentionAnchor + 1 + mentionQuery.length);
        const token = '@' + c.name;
        draft = before + token + ' ' + after;
        if (!draftMentions.some((x) => x.id === c.id)) draftMentions = [...draftMentions, { id: c.id, name: c.name }];
        rememberDraft();
        mentionOpen = false;
        await tick();
        const caret = (before + token + ' ').length;
        if (composerEl) { composerEl.focus(); composerEl.setSelectionRange(caret, caret); }
    }
    // The mention menu goes first via `before` composerKeydown: Arrow/Enter/Tab/Escape pick a candidate instead of sending.
    function mentionMenuKeydown(e) {
        const cands = conv().mentionCandidatesFor(mentionQuery);
        if (!mentionOpen || !cands.length) return false;
        if (e.key === 'ArrowDown') { e.preventDefault(); mentionIndex = (mentionIndex + 1) % cands.length; return true; }
        if (e.key === 'ArrowUp') { e.preventDefault(); mentionIndex = (mentionIndex - 1 + cands.length) % cands.length; return true; }
        if (e.key === 'Enter' || e.key === 'Tab') { e.preventDefault(); pickMention(cands[mentionIndex]); return true; }
        if (e.key === 'Escape') { e.preventDefault(); mentionOpen = false; return true; }
        return false;
    }
    const onComposerKey = composerKeydown({ send: sendMsg, before: mentionMenuKeydown });
    async function openSearchResult(c, query) {
        chatSearchOpen = true;
        chatQuery = query.trim();
        await selectConversation(c);
    }
    function toggleChatSearch() {
        chatSearchOpen = !chatSearchOpen;
        if (!chatSearchOpen) chatQuery = '';
        resetWindow();
    }

    async function addContact() {
        addError = '';
        const id = newId.trim().toLowerCase();
        if (!/^[0-9a-f]{64}$/.test(id)) { addError = tr('store.addHex'); return false; }
        if (id === myId()) { addError = tr('store.addSelf'); return false; }
        try {
            await contacts().addContact(id);
            newId = '';
            return true;
        }
        catch (_) { addError = tr('store.addFailed'); return false; }
    }
    function toggleMute(c, e) { e?.stopPropagation(); conv().toggleMute(c); }

    async function loadNearby() {
        if (!svc.lan) return;
        nearbyLoading = true;
        try {
            const list = await svc.lan.neighbors();
            nearby = list.filter((n) => n.endpoint_id !== myId());
        }
        catch (_) { nearby = []; }
        finally { nearbyLoading = false; }
    }
    async function addFromNearby(entry) {
        try {
            await contacts().addContact(entry.endpoint_id, true); // kontak dari mDNS dipercaya
            nearby = nearby.filter((n) => n.endpoint_id !== entry.endpoint_id);
        }
        catch (_) { addError = tr('store.addFailed'); }
    }
    async function addFromQr({ endpoint_id, nonce }) {
        try {
            await contacts().addContact(endpoint_id, true, nonce);
            return true;
        }
        catch (_) { addError = tr('store.qrInvalid'); return false; }
    }
    async function searchHandle() {
        searchError = ''; searchResult = null;
        const q = searchQuery.trim();
        if (!q) return;
        try {
            searchResult = await svc.presence.search(q);
        }
        catch (_) { searchError = tr('store.searchNone'); }
    }
    async function addFromSearch() {
        if (!searchResult) return;
        try {
            await contacts().addContact(searchResult.endpoint_id);
            searchResult = null; searchQuery = '';
        }
        catch (_) { addError = tr('store.addFailed'); }
    }
    async function searchDirectory() {
        const q = dirQuery.trim();
        if (!q) { dirResults = []; dirSearched = false; return; }
        dirLoading = true;
        try {
            const data = await svc.contacts.search(q);
            dirResults = Array.isArray(data) ? data : [];
        }
        catch (_) { dirResults = []; }
        finally { dirLoading = false; dirSearched = true; }
    }
    async function addFromDirectory(entry) {
        try {
            await contacts().addContact(entry.endpoint_id);
            dirResults = dirResults.filter((d) => d.endpoint_id !== entry.endpoint_id);
            if (!dirResults.length) dirSearched = false;  // habis karena ditambahkan, bukan nol hasil
        }
        catch (_) { addError = tr('store.addFailed'); }
    }

    function openSettingsDialog() {
        ctx?.ui?.dialog?.({ component: SettingsDialog, chrome: false, width: '34rem', props: { chat: hub.chat, identity: hub.identity, conversations: hub.conversations, view: api } });
    }
    function openComposeDialog() {
        contacts().refreshContacts?.(); // snapshot terbaru dari daemon
        ctx?.ui?.dialog?.({ component: ComposeDialog, chrome: false, width: '22rem', props: { chat: hub.chat, contacts: hub.contacts, view: api, toast } });
    }
    function openPeerMap() {
        ctx?.openWindow?.({ pluginSlug: SLUG, instanceKey: 'peer-map', args: { view: 'peer-map' }, title: 'Peer Map' });
    }
    function openDocument(m) {
        const kind = docPreviewKind(m?.file?.name);
        const src = conv().mediaSrc(m?.file);
        if (!kind || !src) return;
        ctx?.ui?.dialog?.({ component: DocumentDialog, chrome: false, width: '60rem', props: { t: ctx.t, src, kind, name: m.file.name, size: m.file.size } });
    }
    // Invites carry the group key and cards have their own share flow, so neither is forwardable.
    function canForward(m) {
        if (!m || m.deleted || m.invite || m.card || m.locked || m.sys || m.status === 'failed') return false;
        if (m.file) return !!(m.file.id || m.file.localUrl);
        return !!(m.text && m.text.trim());
    }
    function openForwardDialog(m) {
        if (!canForward(m)) return;
        ctx?.ui?.dialog?.({ component: ForwardDialog, chrome: false, width: '22rem', props: { chat: hub.chat, view: api, message: m } });
    }
    // The send paths use the open conversation, so the target is opened first.
    async function forwardTo(target, m) {
        if (!target || !canForward(m)) return false;
        let file = null;
        if (m.file) {
            file = await conv().fileForForward(m);
            if (!file) {
                toast({ message: tr('store.forwardNotReady'), variant: 'warn' });
                return false;
            }
        }
        await selectConversation(target);
        if (file) await conv().sendForwardedFile(file, m.file);
        else await conv().deliver(target.topic, m.text, null, null);
        return true;
    }
    async function deleteForEveryone(m) {
        if (!conv().canDelete(m)) return;
        const ok = await ctx?.ui?.confirm?.({ message: tr('store.deleteMessageConfirm'), confirmLabel: tr('store.delete') });
        if (!ok) return;
        if (replyingTo === m) replyingTo = null;
        if (editingMsg === m) cancelEdit();
        await conv().deleteForEveryone(m);
    }
    function openRenameContactDialog(c) {
        if (!c || c.kind !== 'direct') return;
        ctx?.ui?.dialog?.({ component: RenameContactDialog, chrome: false, width: '22rem', props: { contacts: hub.contacts, presence: hub.presence, conv: c } });
    }

    async function createGroup({ title, members }) {
        const g = hub.groups.createGroup({ title, members });
        toast({ message: tr('store.groupCreated', { title: g.title }), variant: 'success' });
        await tick();
        const c = conv().convList.find((x) => x.topic === g.topic);
        if (c) await selectConversation(c);
        await inviteToGroup(g);
    }
    function openAddMembersDialog(group) {
        if (!group) return;
        contacts().refreshContacts?.();
        ctx?.ui?.dialog?.({
            component: AddMembersDialog, chrome: false, width: '22rem',
            props: { chat: hub.chat, group, onSubmit: (ids) => addGroupMembers(group, ids) },
        });
    }
    async function addGroupMembers(group, ids) {
        const res = await hub.groups.addMembers(group, ids);
        if (!res.added) return;
        toast(res.sent === res.added
            ? { message: tr('store.membersAdded', { count: res.added }), variant: 'success' }
            : { message: tr('store.membersAddedPartial', { added: res.added, sent: res.sent }), variant: 'warn' });
    }
    async function inviteToGroup(group) {
        const sent = await hub.groups.inviteToGroup(group);
        toast(sent
            ? { message: tr('store.inviteSent', { count: sent }), variant: 'success' }
            : { message: tr('store.inviteFailed'), variant: 'warn' });
    }
    /** Remove a group member; the confirm says the history on their device stays theirs (rotation only closes later messages). */
    async function removeGroupMember(group, memberId) {
        if (!group || !memberId) return;
        const nama = hub.contacts.senderName(memberId);
        const ok = await ctx?.ui?.confirm?.({
            message: tr('store.removeMemberConfirm', { name: nama, title: group.title }),
            confirmLabel: tr('store.remove'),
        });
        if (!ok) return;
        const res = await hub.groups.removeMember(group, memberId);
        if (!res?.rotated) {
            toast({ message: tr('store.removeMemberFailed'), variant: 'warn' });
            return;
        }
        toast(res.sent
            ? { message: tr('store.memberRemoved', { name: nama, count: res.sent }), variant: 'success' }
            : { message: tr('store.memberRemovedPending', { name: nama }), variant: 'warn' });
    }

    async function rotateGroupKey(group) {
        if (!group) return;
        const ok = await ctx?.ui?.confirm?.({
            message: tr('store.rotateKeyConfirm', { title: group.title }),
            confirmLabel: tr('store.rotateKey'),
        });
        if (!ok) return;
        const total = (group.members || []).filter((m) => m !== hub.identity.myId).length;
        const res = await hub.groups.rotateKey(group);
        if (!res.rotated) {
            toast({ message: tr('store.rotateKeyFailed'), variant: 'warn' });
            return;
        }
        toast({ message: tr('store.keyRotated', { sent: res.sent, total }), variant: res.sent === total ? 'success' : 'warn' });
    }

    async function leaveGroup(group) {
        if (!group) return;
        const ok = await ctx?.ui?.confirm?.({
            message: tr('store.leaveConfirm', { title: group.title }),
            confirmLabel: tr('store.leave'),
        });
        if (!ok) return;
        const done = await hub.groups.leaveGroup(group);
        toast(done ? { message: tr('store.leftGroup', { title: group.title }), variant: 'success' } : { message: tr('store.leaveFailed'), variant: 'warn' });
    }
    function openRenameGroupDialog(group) {
        if (!group) return;
        ctx?.ui?.dialog?.({
            component: RenameGroupDialog, chrome: false, width: '22rem',
            props: { group, onSubmit: (title) => hub.groups.renameGroup(group, title) },
        });
    }
    async function changeGroupPhoto(group, file) {
        if (!group || !file) return;
        let image;
        try { image = await fileToAvatar(file); }
        catch (_) { toast({ message: tr('store.photoUnusable'), variant: 'warn' }); return; }
        const done = await hub.groups.setPhoto(group, image);
        if (!done) toast({ message: tr('store.photoFailed'), variant: 'warn' });
    }

    async function setGroupAdmin(group, memberId, on) {
        const nama = hub.contacts.senderName(memberId);
        const ok = await hub.groups.setAdmin(group, memberId, on);
        toast(ok
            ? { message: tr(on ? 'store.adminOn' : 'store.adminOff', { name: nama }), variant: 'success' }
            : { message: tr('store.adminFailed'), variant: 'warn' });
    }

    async function acceptInvite(inv, from = null) {
        if (!inv) return;
        hub.groups.acceptInvite(inv, from);
        await tick();
        const c = conv().convList.find((x) => x.topic === inv.topic);
        if (c) selectConversation(c);
        toast({ message: tr('store.groupJoined', { title: inv.title }), variant: 'success' });
    }
    async function removeConv(c, e) {
        e?.stopPropagation();
        if (c.kind === 'group') {
            const ok = await ctx?.ui?.confirm?.({ message: tr('store.leaveGroupConfirm', { title: c.title }), confirmLabel: tr('store.delete') });
            if (!ok) return;
            if (c.group && !c.group.inactive) await hub.groups.leaveGroup(c.group);
            await hub.groups.removeGroupLocal(c);
            conv().closeIfActive(c);
        } else {
            // `POST /docs/forget` is local only and the doc is a CRDT: history can return via catch-up, so the text must not promise permanent deletion.
            const ok = await ctx?.ui?.confirm?.({ message: tr('store.deleteContactConfirm', { title: c.title }), confirmLabel: tr('store.delete') });
            if (!ok) return;
            try { await contacts().removeContact(c); conv().closeIfActive(c); }
            catch (_) { toast({ message: tr('store.deleteContactFailed'), variant: 'danger' }); }
        }
    }
    async function copyId() {
        const id = myId();
        if (!id) { toast({ message: tr('store.idNotReady'), variant: 'warn' }); return; }
        let ok = false;
        try {
            if (navigator.clipboard && window.isSecureContext) { await navigator.clipboard.writeText(id); ok = true; }
        } catch (_) {}
        if (!ok) {
            try {
                const ta = document.createElement('textarea');
                ta.value = id; ta.setAttribute('readonly', '');
                ta.style.position = 'fixed'; ta.style.top = '-1000px';
                document.body.appendChild(ta); ta.select();
                ok = document.execCommand('copy'); document.body.removeChild(ta);
            } catch (_) {}
        }
        toast({ message: ok ? tr('store.idCopied') : tr('store.idCopyFailed'), variant: ok ? 'success' : 'danger' });
    }

    function destroy() {
        if (recording) cancelRecording();
        if (draftSaveTimer) persistDrafts();
    }

    const api = {
        get draft() { return draft; }, set draft(v) { draft = v; rememberDraft(); },
        // Typing again clears the old error message.
        get newId() { return newId; }, set newId(v) { newId = v; addError = ''; },
        get addError() { return addError; },
        get nearby() { return nearby; },
        get nearbyLoading() { return nearbyLoading; },
        get searchQuery() { return searchQuery; }, set searchQuery(v) { searchQuery = v; },
        get searchResult() { return searchResult; },
        get searchError() { return searchError; },
        get dirQuery() { return dirQuery; }, set dirQuery(v) { dirQuery = v; },
        get dirResults() { return dirResults; },
        get dirSearched() { return dirSearched; },
        get dirLoading() { return dirLoading; },
        get search() { return search; }, set search(v) { search = v; },
        get filterTab() { return filterTab; }, set filterTab(v) { filterTab = v; },
        get replyingTo() { return replyingTo; },
        get editingMsg() { return editingMsg; },
        get reactBarFor() { return reactBarFor; },
        get readersFor() { return readersFor; },
        get mentionOpen() { return mentionOpen; },
        get mentionQuery() { return mentionQuery; },
        get mentionIndex() { return mentionIndex; }, set mentionIndex(v) { mentionIndex = v; },
        get atBottom() { return atBottom; },
        get call() { return call; },
        get callMinimized() { return callMinimized; },
        get viewer() { return viewer; },
        get uploading() { return uploading; },
        get dragOver() { return dragOver; }, set dragOver(v) { dragOver = v; },
        get emojiOpen() { return emojiOpen; }, set emojiOpen(v) { emojiOpen = v; },
        get chatSearchOpen() { return chatSearchOpen; },
        get chatQuery() { return chatQuery; }, set chatQuery(v) { chatQuery = v; resetWindow(); },
        get recording() { return recording; },
        get recSeconds() { return recSeconds; },
        QUICK_REACTIONS,
        setScrollEl(el) { scrollEl = el; },
        encodeMentions, decodeMentions, renderMentionParts,
        scrollToBottom, onThreadScroll, jumpToBottom,
        get shownCount() { return shownCount; },
        loadOlder, resetWindow,
        onCallSignal, startCall, endCall, minimizeCall, expandCall, closeViewer,
        setRemoteStream, onWindowBlurred, onWindowFocused,
        selectConversation, openSearchResult, sendMsg, startReply, cancelReply, startEdit, cancelEdit,
        toggleReactBar, reactAndClose, toggleReaders,
        doSendFile, doSendVoice, onDrop, openViewer,
        startRecording, finishRecording, cancelRecording,
        addEmoji, onComposerInput, pickMention, onComposerKey, toggleChatSearch,
        addContact, toggleMute,
        loadNearby, addFromNearby, addFromQr, searchHandle, addFromSearch, searchDirectory, addFromDirectory,
        openSettingsDialog, openComposeDialog, openPeerMap, openRenameContactDialog, openDocument,
        canForward, openForwardDialog, forwardTo, deleteForEveryone,
        canDelete: (m) => conv().canDelete(m),
        createGroup, inviteToGroup, openAddMembersDialog, acceptInvite, removeGroupMember, setGroupAdmin, rotateGroupKey, leaveGroup, openRenameGroupDialog, changeGroupPhoto, removeConv, copyId,
        destroy,
    };
    return api;
}
