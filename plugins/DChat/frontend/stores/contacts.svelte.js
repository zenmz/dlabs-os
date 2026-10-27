// stores/contacts.svelte.js — direktori kontak + kontak "aktif" (known) + derivasi topic 1:1.
//   contacts        : seluruh ContactStore daemon (bisa besar; sidebar cuma render yg known)
//   knownContactIds : kontak yang pernah diajak chat (localStorage per-identitas)
//   topicByContact  : endpoint_id → topic 1:1 (sha256 pasangan terurut)
// deps: { svc, toast, hub } — hub.identity.myId, hub.presence.pinContact/unpin,
//       hub.conversations.joinAllKnown (late-bound).
//
// Namespace localStorage `dchatv2.*` — DIPERTAHANKAN apa adanya walau plugin lama sudah
// dihapus dan slug kini `dchat`: key `dchat.*` masih menyimpan state plugin lama dengan
// bentuk berbeda (arsip/favorit/starred), jadi mengganti nama namespace = risiko merusak
// state kontak yang sedang dipakai tanpa manfaat yang terlihat user. Key `dchat.*` kini
// read-only peninggalan: dibaca sekali sebagai SEED saat `dchatv2.*` belum ada.

import { shortId } from '../lib/format.js';

export function createContactsStore({ svc, toast, hub }) {
    const emitToast = (m) => toast?.(m);
    const myId = () => hub.identity.myId;

    let contacts = $state([]);
    let knownContactIds = $state(new Set());
    let topicByContact = $state({});

    // endpoint_id yang muncul via pesan MASUK tapi belum ada di direktori daemon (kontak-sync
    // belum tiba). refreshContacts mempertahankan placeholder ini agar conv yang baru ter-surface
    // tak berkedip hilang. Non-reaktif.
    const inboundPlaceholders = new Set();

    // — persistensi known (namespace `dchatv2.*`, seed sekali dari key `dchat.*` lama) —
    function loadKnownFromStorage({ persist = true } = {}) {
        const id = myId();
        const raw = localStorage.getItem('dchatv2.known.' + id);
        if (raw != null) {
            try { return new Set(JSON.parse(raw) || []); } catch (_) { return new Set(); }
        }
        // Seed sekali dari key `dchat.known.*` lama — dibaca saja, tak pernah menulis balik.
        const legacy = localStorage.getItem('dchat.known.' + id);
        if (legacy != null) {
            try { const s = new Set(JSON.parse(legacy) || []); if (persist) saveKnown(s); return s; } catch (_) {}
        }
        return null; // belum pernah disimpan sama sekali.
    }
    function saveKnown(set = knownContactIds) {
        const id = myId();
        if (!id) return; // myId null (daemon belum terjangkau) → jangan persist ke key '…null'.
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
        // TIDAK di-seed dari `contacts` (ContactStore) — itu direktori yang ditemukan, bukan
        // riwayat percakapan. Fresh → mulai kosong; percakapan 1:1 yang sudah ada ter-surface
        // lewat surfaceOfflineDocs (conversations engine).
        knownContactIds = known ?? new Set();
        if (known == null) saveKnown();
        hub.presence.ensureKnownPinned(knownContactIds); // background
    }
    // Share window: read the directory and known list only; storage and pins stay the main window's.
    async function bootReadOnly() {
        await refreshContacts();
        try { knownContactIds = loadKnownFromStorage({ persist: false }) ?? new Set(); } catch (_) { knownContactIds = new Set(); }
    }

    async function refreshContacts() {
        let list = [];
        try { list = await svc.contacts.list(); } catch (_) { list = []; }
        // Resolusi nama tampilan: override lokal menang, lalu nickname broadcast, lalu endpoint_id.
        list = list.map((c) => ({ ...c, name: c.local_name || c.nickname || shortId(c.endpoint_id) }));
        // ContactStore selalu punya record diri sendiri — jangan tampilkan diri sendiri.
        contacts = list.filter((c) => c.endpoint_id !== myId());
        // Pertahankan placeholder pesan-masuk yang belum ada di direktori.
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

    // Diurut di sini, bukan dipasrahkan ke sumbernya: `/contacts` mengurut by nama tapi
    // `/contacts/search` mengurut by endpoint_id, dan placeholder pesan-masuk ditempelkan
    // di ekor apa pun urutan aslinya.
    function byName(list) {
        return [...list].sort((a, b) =>
            (a.name || a.endpoint_id).localeCompare(b.name || b.endpoint_id, undefined, { sensitivity: 'base' }),
        );
    }

    async function addContact(id, trusted, qrNonce) {
        await svc.contacts.add(id, trusted, qrNonce); // lempar → dialog tampilkan error
        await refreshContacts();
        markKnown(id); // aksi eksplisit user → langsung muncul di sidebar
        hub.conversations.joinAllKnown(); // subscribe topic-nya sekarang
        hub.presence.pinContact(id); // sidebar = auto-connect (background)
    }

    // Buka/mulai percakapan 1:1 dgn kontak yang SUDAH ada di direktori tapi belum diajak chat.
    async function startDirect(endpointId) {
        if (!endpointId || endpointId === myId()) return null;
        if (!myId()) {
            emitToast({ message: 'Identitas P2P belum siap (daemon belum terjangkau) — coba lagi sebentar.', variant: 'danger' });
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

    // Pastikan percakapan 1:1 ter-surface saat lawan chat kita duluan. Idempoten. Verifikasi
    // POSITIF: `topic` HARUS topic 1:1 dgn `author` (topicFor pasangan terurut, simetris) —
    // bukan topic grup. Async karena topicFor async saat pengirim belum di direktori.
    async function ensureInboundSurfaced(topic, author) {
        if (!author || author === myId() || !myId() || knownContactIds.has(author)) return;
        const expected = topicByContact[author] || (await svc.topicFor(myId(), author));
        if (topic !== expected) return; // bukan topic 1:1 dgn author → jangan surface
        if (knownContactIds.has(author)) return; // bisa berubah selama await
        markKnown(author);
        if (!topicByContact[author]) topicByContact = { ...topicByContact, [author]: expected };
        if (!contacts.some((c) => c.endpoint_id === author)) {
            inboundPlaceholders.add(author);
            contacts = byName([...contacts, { endpoint_id: author, name: shortId(author) }]);
            refreshContacts();
        }
        hub.presence.pinContact(author); // konsisten dgn startDirect/addContact
    }

    // Override nama lokal utk 1 kontak (local_name) — hanya di sisi kita. Kosong → hapus.
    async function renameContact(endpointId, localName) {
        try {
            await svc.contacts.setLocalName(endpointId, (localName || '').trim() || null);
            await refreshContacts();
        } catch (_) {
            emitToast({ message: 'Gagal mengubah nama kontak', variant: 'danger' });
        }
    }

    async function removeContact(conv) {
        await svc.contacts.remove(conv.cid); // lempar → toast di pemanggil
        hub.presence.unpin(conv.cid);
        const t = topicByContact[conv.cid];
        // Riwayatnya ikut, dan ini urutan yang penting: doc dilupakan SEBELUM topicByContact
        // dibuang, selagi topicnya masih diketahui. Tanpa langkah ini kontaknya hilang dari
        // sidebar tapi docnya tinggal, dan reload berikutnya membangun percakapannya kembali
        // dari daftar doc — kali ini tanpa alias, cuma endpoint_id hex mentah.
        // Kegagalannya sengaja TIDAK melempar: kontaknya sudah benar-benar terhapus di baris
        // pertama, jadi menggagalkan seluruh operasi hanya akan meninggalkan keadaan separuh
        // yang lebih membingungkan daripada riwayat yang tertinggal. Tapi ia juga tak boleh
        // DITELAN — dialognya baru saja menjanjikan riwayatnya ikut terhapus, jadi kalau itu
        // gagal user harus tahu.
        if (t) {
            try { await svc.forgetDoc(t); }
            catch (_) {
                emitToast({ message: 'Kontak terhapus, tapi riwayat chatnya gagal dihapus', variant: 'warn' });
            }
        }
        if (t) { const nx = { ...topicByContact }; delete nx[conv.cid]; topicByContact = nx; }
        // hapus dari known juga (percakapan hilang dari sidebar)
        if (knownContactIds.has(conv.cid)) {
            const nk = new Set(knownContactIds); nk.delete(conv.cid); knownContactIds = nk; saveKnown();
        }
        await refreshContacts();
    }

    // Resolusi nama pengirim (dipakai lintas store/komponen).
    function senderName(id) {
        if (id === myId()) return 'Kamu';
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
