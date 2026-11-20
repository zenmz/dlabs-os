// stores/view.svelte.js — STATE UI-EPHEMERAL + ORKESTRASI interaksi DChat (runes). Dipisah
// dari mesin percakapan supaya komponen berbagi state view lewat context (useDchat) tanpa
// props-drilling. Batas: view = draft/reply/edit/mention/rekam/scroll/call/viewer/search +
// jahitan UI ke domain (hub.*) & side-channel (svc.signal, ctx.ui.*).
//
// deps: { hub, svc, ctx, focus, ComposeDialog, SettingsDialog, RenameContactDialog, DocumentDialog }.

import { tick } from 'svelte';
import { MENTION_RE, encodeMentions as _encodeMentions, decodeMentions as _decodeMentions, renderMentionParts as _renderMentionParts } from '../lib/mentions.js';
import PipCall from '../components/PipCall.svelte';
import { composerKeydown } from '@dlabsos/kernel/lib/formKeys.js';
import { docPreviewKind, recordSupportReason } from '../lib/media.js';
import { WINDOW_STEP } from '../lib/window.js';
import { draftKey, readDrafts, withDraft } from '../lib/drafts.js';

export const QUICK_REACTIONS = ['❤️', '👍', '😂', '😮', '😢', '🙏'];
const SLUG = 'dchat';

export function createViewStore({ hub, svc, ctx, focus, ComposeDialog, SettingsDialog, RenameContactDialog, DocumentDialog }) {
    const toast = (m) => ctx?.ui?.toast?.(m);
    const contacts = () => hub.contacts;
    const conv = () => hub.conversations;
    const myId = () => hub.identity.myId;

    // — state UI —
    let draft = $state('');
    let newId = $state(''), addError = $state('');
    let nearby = $state([]), nearbyLoading = $state(false);
    let searchQuery = $state(''), searchResult = $state(null), searchError = $state('');
    let dirQuery = $state(''), dirResults = $state([]), dirLoading = $state(false);
    let dirSearched = $state(false);
    // `dirSearched` memisahkan "belum pernah mencari" dari "sudah mencari, nol hasil". Tanpa
    // pembeda itu, pencarian direktori global yang tak menemukan apa pun tak menampilkan APA PUN
    // — tak ada hasil, tak ada pesan — dan user tak bisa membedakannya dari pencarian yang belum
    // jalan atau masih berjalan. Field handle tepat di atasnya sudah punya `searchError`; yang
    // ini diam.
    let search = $state('');
    let filterTab = $state('all'); // 'all' | 'unread' | 'groups' (favorit/arsip dibuang)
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
    // Berapa pesan TERAKHIR yang boleh masuk DOM. Riwayat penuh tetap di memori; ini murni
    // pagar render (lihat lib/window.js untuk angka yang mendasarinya).
    let shownCount = $state(WINDOW_STEP);
    let loadingOlder = false;   // penjaga re-entrancy: event scroll berdentum saat `tick` ditunggu

    let scrollEl = null, composerEl = null;
    let drafts = null, draftsOwner = null, draftSaveTimer = null;
    let recTimer = null, mediaRecorder = null, recChunks = [], recStream = null, recStartMs = 0;

    // — mention wrapper (suntik state view/roster ke fungsi murni lib) —
    const encodeMentions = (text) => _encodeMentions(text, draftMentions);
    const decodeMentions = (text) => _decodeMentions(text, contacts().senderName);
    const renderMentionParts = (text) => _renderMentionParts(text, myId());

    // — scroll —
    function scrollToBottom() { if (scrollEl) scrollEl.scrollTop = scrollEl.scrollHeight; }
    function onThreadScroll() {
        if (!scrollEl) return;
        atBottom = scrollEl.scrollHeight - scrollEl.scrollTop - scrollEl.clientHeight < 120;
        // `!atBottom` BUKAN hiasan. Kalau jendela awal kebetulan muat seluruhnya di viewport,
        // scrollTop selamanya 0 — tanpa syarat ini muat-lama akan memicu dirinya sendiri
        // berulang sampai SELURUH riwayat masuk DOM, persis cacat yang mau dicegah. Untuk
        // percakapan sependek itu tombol "Muat … pesan lebih lama" yang jadi jalannya.
        if (!atBottom && scrollEl.scrollTop < 240) loadOlder();
    }
    function jumpToBottom() { atBottom = true; scrollToBottom(); }
    /** Ganti percakapan / buka-tutup pencarian → jendela mulai dari nol lagi. */
    function resetWindow() { shownCount = WINDOW_STEP; loadingOlder = false; }
    /**
     * Perbesar jendela satu langkah ke arah masa lalu, DENGAN menjaga pesan yang sedang dibaca
     * tetap di tempatnya. Tanpa penjangkaran ini daftar bertambah tinggi di ATAS titik baca dan
     * layar melompat — fiturnya terasa rusak walau datanya benar.
     */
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

    // — panggilan (WebRTC) —
    function onCallSignal(evt) {
        const d = evt?.data || {};
        if (d.t !== 'offer') return;
        if (call) { svc.signal(evt.from, { t: 'reject' }).catch(() => {}); return; }
        const kind = d.kind === 'screen' ? 'screen' : d.kind === 'voice' ? 'voice' : 'camera';
        call = { peer: evt.from, mode: 'callee', offer: d, kind };
        if (!focus?.windowActive) {
            const label = kind === 'screen' ? 'membagikan layar' : kind === 'voice' ? 'menelepon (suara)' : 'menelepon (video)';
            dismissIncomingToast = ctx?.ui?.toast?.({
                title: 'Panggilan masuk',
                message: `${contacts().senderName(evt.from)} ${label}`,
                variant: 'info',
                duration: 30000,
                action: { label: 'Buka', onClick: () => ctx?.openWindow?.({ pluginSlug: SLUG }) },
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

    // — PiP mengambang —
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

    // — draft per percakapan —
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

    // — buka percakapan (reset UI + domain open) —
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

    // — kirim / edit —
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
    function startReply(m) { if (m.file) return; replyingTo = m; editingMsg = null; }
    function cancelReply() { replyingTo = null; }
    function startEdit(m) {
        if (m.author !== myId() || m.file) return;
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

    // — file / voice —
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
        if (conv().selected?.kind !== 'direct') return;
        const f = e.dataTransfer?.files?.[0];
        if (f) doSendFile(f);
    }
    function openViewer(m) {
        const media = conv().messages.filter((x) => x.file?.media);
        const items = media.map((x) => ({ src: conv().mediaSrc(x.file), kind: x.file.media, name: x.file.name }));
        const index = Math.max(0, media.findIndex((x) => x.id === m.id));
        viewer = { items, index };
    }

    // — rekam pesan suara (MediaRecorder) —
    async function startRecording() {
        if (recording || conv().selected?.kind !== 'direct') return;
        // Konteks tak aman diperiksa SEBELUM memanggil, supaya alasannya benar. Tanpa ini
        // `navigator.mediaDevices` yang undefined melempar TypeError ke catch di bawah dan
        // user diberi tahu mikrofonnya "diblokir" — diagnosis yang mengirimnya mencari izin
        // yang tak pernah ditolak siapa pun.
        const alasan = recordSupportReason();
        if (alasan) { toast({ message: alasan, variant: 'danger' }); return; }
        try {
            recStream = await navigator.mediaDevices.getUserMedia({ audio: true });
        } catch (_) {
            toast({ message: 'Akses mikrofon diblokir — izinkan di pengaturan browser', variant: 'danger' });
            return;
        }
        recChunks = [];
        try {
            mediaRecorder = new MediaRecorder(recStream);
            mediaRecorder.ondataavailable = (e) => { if (e.data?.size) recChunks.push(e.data); };
            mediaRecorder.start();
        } catch (_) {
            stopRecTracks(); mediaRecorder = null;
            toast({ message: 'Perekaman tak didukung di browser ini', variant: 'danger' });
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
            else toast({ message: 'Rekaman terlalu pendek', variant: 'warn' });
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

    // — emoji / mention menu —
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
    // Menu mention (@nama) didahulukan lewat `before` composerKeydown — Arrow/Enter/Tab/
    // Escape dipakai memilih kandidat, bukan mengirim. Kirim (Enter/Cmd-Ctrl+Enter, aman
    // dari IME) baru ditangani composerKeydown sendiri kalau menu tak menyerap event-nya.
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
    function toggleChatSearch() {
        chatSearchOpen = !chatSearchOpen;
        if (!chatSearchOpen) chatQuery = '';
        resetWindow();
    }

    // — kontak (validasi UI; domain di store) —
    async function addContact() {
        addError = '';
        const id = newId.trim().toLowerCase();
        if (!/^[0-9a-f]{64}$/.test(id)) { addError = 'Endpoint ID harus 64 karakter hex.'; return false; }
        if (id === myId()) { addError = 'Itu ID kamu sendiri.'; return false; }
        try {
            await contacts().addContact(id);
            newId = '';
            return true;
        }
        catch (_) { addError = 'Gagal menambah kontak.'; return false; }
    }
    function toggleMute(c, e) { e?.stopPropagation(); conv().toggleMute(c); }

    // — nearby LAN (mDNS) & cari handle (presence cache) —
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
            await contacts().addContact(entry.endpoint_id, true); // mDNS = trusted
            nearby = nearby.filter((n) => n.endpoint_id !== entry.endpoint_id);
        }
        catch (_) { addError = 'Gagal menambah kontak.'; }
    }
    async function addFromQr({ endpoint_id, nonce }) {
        try {
            await contacts().addContact(endpoint_id, true, nonce);
            return true;
        }
        catch (_) { addError = 'QR tak valid / sudah kedaluwarsa.'; return false; }
    }
    async function searchHandle() {
        searchError = ''; searchResult = null;
        const q = searchQuery.trim();
        if (!q) return;
        try {
            searchResult = await svc.presence.search(q);
        }
        catch (_) { searchError = 'Tidak ditemukan / presence tak dikonfigurasi.'; }
    }
    async function addFromSearch() {
        if (!searchResult) return;
        try {
            await contacts().addContact(searchResult.endpoint_id);
            searchResult = null; searchQuery = '';
        }
        catch (_) { addError = 'Gagal menambah kontak.'; }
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
            if (!dirResults.length) dirSearched = false;  // daftar habis karena DITAMBAHKAN, bukan karena nol hasil
        }
        catch (_) { addError = 'Gagal menambah kontak.'; }
    }

    // — dialog (shell core ctx.ui.dialog; komponen render title/footer sendiri via chrome:false) —
    function openSettingsDialog() {
        ctx?.ui?.dialog?.({ component: SettingsDialog, chrome: false, width: '34rem', props: { chat: hub.chat, identity: hub.identity, conversations: hub.conversations, view: api } });
    }
    function openComposeDialog() {
        contacts().refreshContacts?.(); // fresh snapshot dari daemon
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
    function openRenameContactDialog(c) {
        if (!c || c.kind !== 'direct') return;
        ctx?.ui?.dialog?.({ component: RenameContactDialog, chrome: false, width: '22rem', props: { contacts: hub.contacts, presence: hub.presence, conv: c } });
    }

    // — grup / undangan —
    async function createGroup({ title, members }) {
        const g = hub.groups.createGroup({ title, members });
        toast({ message: `Grup "${g.title}" dibuat`, variant: 'success' });
        await tick();
        const c = conv().convList.find((x) => x.topic === g.topic);
        if (c) await selectConversation(c);
        await inviteToGroup(g);
    }
    async function inviteToGroup(group) {
        const sent = await hub.groups.inviteToGroup(group);
        toast(sent
            ? { message: `Undangan grup terkirim ke ${sent} anggota`, variant: 'success' }
            : { message: 'Gagal mengirim undangan (anggota tak terhubung?)', variant: 'warn' });
    }
    /**
     * Keluarkan anggota grup. Konfirmasinya menyebut akibat yang TAK bisa dibatalkan (riwayat
     * yang sudah ada di perangkat orang itu tetap miliknya) supaya user tak mengira ini
     * menghapus jejak — yang dibeli rotasi cuma pesan SESUDAH ini.
     */
    async function removeGroupMember(group, memberId) {
        if (!group || !memberId) return;
        const nama = hub.contacts.senderName(memberId);
        const ok = await ctx?.ui?.confirm?.({
            message: `Keluarkan ${nama} dari grup "${group.title}"? Kunci grup diganti, jadi ia tak bisa membaca pesan berikutnya — tapi pesan yang sudah ia terima tetap ada padanya.`,
            confirmLabel: 'Keluarkan',
        });
        if (!ok) return;
        const res = await hub.groups.removeMember(group, memberId);
        if (!res?.rotated) {
            toast({ message: 'Gagal mengeluarkan anggota', variant: 'warn' });
            return;
        }
        toast(res.sent
            ? { message: `${nama} dikeluarkan, kunci baru terkirim ke ${res.sent} anggota`, variant: 'success' }
            : { message: `${nama} dikeluarkan. Kunci baru belum sampai ke siapa pun (anggota lain offline) — menyusul lewat mailbox`, variant: 'warn' });
    }

    async function acceptInvite(inv) {
        if (!inv) return;
        hub.groups.acceptInvite(inv);
        await tick();
        const c = conv().convList.find((x) => x.topic === inv.topic);
        if (c) selectConversation(c);
        toast({ message: `Bergabung ke grup "${inv.title}"`, variant: 'success' });
    }
    async function removeConv(c, e) {
        e?.stopPropagation();
        if (c.kind === 'group') {
            const ok = await ctx?.ui?.confirm?.({ message: `Keluar & hapus grup "${c.title}"? Riwayat lokal ikut terhapus dan tak bisa dibatalkan.`, confirmLabel: 'Hapus' });
            if (!ok) return;
            await hub.groups.removeGroupLocal(c);
            conv().closeIfActive(c);
        } else {
            // Teks konfirmasi ini TIDAK boleh menjanjikan lebih dari yang benar-benar terjadi.
            // Penghapusan lewat `POST /docs/forget` bersifat LOKAL, sedangkan docnya CRDT:
            // lawan bicara masih memegang salinannya, jadi begitu percakapan itu di-join lagi
            // (mis. ia menyapa duluan → ensureJoined → catch-up), riwayat lama ikut mengalir
            // kembali. Jangan tulis "tak bisa dibatalkan" — itu tidak benar untuk kasus ini.
            const ok = await ctx?.ui?.confirm?.({ message: `Hapus ${c.title} beserta riwayat chatnya dari perangkat ini? Salinan di perangkat lawan bicara tak ikut terhapus — kalau kalian mengobrol lagi, riwayat lama bisa ikut kembali.`, confirmLabel: 'Hapus' });
            if (!ok) return;
            try { await contacts().removeContact(c); conv().closeIfActive(c); }
            catch (_) { toast({ message: 'Gagal menghapus kontak', variant: 'danger' }); }
        }
    }
    async function copyId() {
        const id = myId();
        if (!id) { toast({ message: 'Identitas belum siap (daemon P2P mati?)', variant: 'warn' }); return; }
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
        toast({ message: ok ? 'ID disalin ke clipboard' : 'Gagal menyalin ID', variant: ok ? 'success' : 'danger' });
    }

    function destroy() {
        if (recording) cancelRecording();
        if (draftSaveTimer) persistDrafts();
    }

    const api = {
        // getter state UI
        get draft() { return draft; }, set draft(v) { draft = v; rememberDraft(); },
        // Mengetik ulang = user sedang memperbaiki input; pesan error lama yang masih
        // terpampang di bawah field jadi menuduh nilai yang sudah tak ada lagi.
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
        selectConversation, sendMsg, startReply, cancelReply, startEdit, cancelEdit,
        toggleReactBar, reactAndClose, toggleReaders,
        doSendFile, doSendVoice, onDrop, openViewer,
        startRecording, finishRecording, cancelRecording,
        addEmoji, onComposerInput, pickMention, onComposerKey, toggleChatSearch,
        addContact, toggleMute,
        loadNearby, addFromNearby, addFromQr, searchHandle, addFromSearch, searchDirectory, addFromDirectory,
        openSettingsDialog, openComposeDialog, openPeerMap, openRenameContactDialog, openDocument,
        createGroup, inviteToGroup, acceptInvite, removeGroupMember, removeConv, copyId,
        destroy,
    };
    return api;
}
