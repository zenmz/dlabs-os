// stores/groups.svelte.js — daftar grup lokal + lifecycle (buat/undang/terima/hapus).
// Grup = konstruksi FE (localStorage, topic gossip acak); undangan = pesan 1:1 ber-sentinel
// dchat:invite membawa keyHex. deps: { svc, toast, hub } — hub.identity.myId,
// hub.conversations.joinAllKnown (late-bound).
//
// Namespace `dchatv2.groups.*` (lib/groups.js) — di-seed sekali dari key `dchat.groups.*`
// peninggalan plugin lama; nama namespace sengaja tak diganti (lihat contacts.svelte.js).

import {
    loadGroups, addGroup, removeGroup, upsertGroupByTopic, saveGroups,
    groupKeys, removeMemberAndRotate, mergeGroupKey,
} from '../lib/groups.js';
import { encodeInvite } from '../lib/invites.js';
import { encodeGroupKey } from '../lib/groupkeys.js';

export function createGroupsStore({ svc, toast, hub }) {
    const myId = () => hub.identity.myId;
    let groups = $state([]);

    function boot() {
        const id = myId();
        let g = loadGroups(id);
        // Seed sekali dari key lama kalau namespace ini masih kosong (dibaca saja).
        if (!g.length) {
            try {
                const raw = localStorage.getItem(`dchat.groups.${id || 'anon'}`);
                const legacy = raw ? JSON.parse(raw) : [];
                if (Array.isArray(legacy) && legacy.length) { saveGroups(id, legacy); g = legacy; }
            } catch (_) {}
        }
        groups = g;
    }

    function createGroup({ title, members }) {
        const g = addGroup(myId(), { title, members });
        groups = loadGroups(myId());
        hub.conversations.joinAllKnown();
        return g;
    }
    function acceptInvite(inv) {
        upsertGroupByTopic(myId(), {
            title: inv.title, members: inv.members.filter((x) => x !== myId()),
            topic: inv.topic, keyHex: inv.keyHex, keys: inv.keys,
        });
        groups = loadGroups(myId());
        hub.conversations.joinAllKnown(); // ensureJoined mendaftarkan keyHex sebelum muat riwayat
    }
    // Hapus grup dari perangkat INI — beserta riwayatnya. Sama seperti hapus kontak, membuang
    // entri grup saja meninggalkan doc topicnya utuh di daemon, dan doc yang masih hidup itu
    // bisa membuat grup "sudah dihapus" terbit lagi. Kegagalan `forgetDoc` tak dilempar: entri
    // grupnya sudah hilang, dan setengah-batal lebih buruk daripada riwayat yang tertinggal.
    async function removeGroupLocal(conv) {
        groups = removeGroup(myId(), conv.gid);
        if (conv?.topic) {
            try { await svc.forgetDoc(conv.topic); }
            catch (_) {
                toast?.({ message: 'Grup terhapus, tapi riwayat chatnya gagal dihapus', variant: 'warn' });
            }
        }
    }

    // Undangan grup: pesan 1:1 ber-sentinel dchat:invite ke tiap peserta (dual-carry).
    // Sertakan keyHex → penerima daftarkan kunci enkripsi topik yang sama. Return jumlah terkirim.
    async function inviteToGroup(group) {
        if (!group || !myId()) return 0;
        const participants = Array.from(new Set([myId(), ...(group.members || [])]));
        // `keys` = SELURUH riwayat kunci, supaya anggota baru bisa membaca percakapan sebelum
        // ia bergabung — tanpa itu ia menerima doc lengkap tapi melihatnya sebagai sampah
        // `dlenc1:`. `keyHex` tetap dikirim demi peer versi lama yang belum paham `keys`.
        const text = encodeInvite({
            topic: group.topic, title: group.title, members: participants,
            keyHex: group.keyHex, keys: groupKeys(group),
        });
        let sent = 0;
        for (const m of participants) {
            if (m === myId()) continue;
            try {
                const dm = await svc.topicFor(myId(), m);
                await hub.conversations.ensureJoinedTopic(dm, [myId(), m]);
                await svc.send(dm, text, null, m); sent++; // dual-carry: undangan pun harus sampai
            } catch (_) { /* satu gagal tak menghentikan sisanya */ }
        }
        return sent;
    }

    /**
     * Keluarkan anggota dari grup: buang dari daftar, rotasi kunci, lalu kirim kunci baru 1:1
     * ke anggota TERSISA. Yang dikeluarkan sengaja tak dikirimi apa pun — ia tetap memegang
     * kunci lama (dan riwayat yang sudah ada di perangkatnya, yang memang tak bisa ditarik
     * kembali), tapi pesan sesudah ini dienkripsi dengan kunci yang tak ia punya.
     *
     * Kalau pengiriman ke sebagian anggota gagal (mereka offline), rotasinya TETAP berlaku:
     * pesan baru sudah pakai kunci baru. Anggota yang belum menerima akan melihat pesan baru
     * sebagai tak terbaca sampai kunci menyusul lewat mailbox — dipilih sadar, karena
     * kebalikannya berarti menunda penutupan akses hanya karena satu peer sedang mati.
     */
    async function removeMember(group, memberId) {
        if (!group?.topic || !memberId || !myId()) return { rotated: false, sent: 0 };
        const res = removeMemberAndRotate(myId(), group.topic, memberId);
        if (!res) return { rotated: false, sent: 0 };
        groups = loadGroups(myId());

        // Daftarkan kunci baru ke daemon SEBELUM mengabari siapa pun: begitu kunci tersebar,
        // pesan balasan bisa datang kapan saja, dan node ini harus sudah bisa membacanya.
        try { await svc.setDocKey(group.topic, { keyHex: res.keyHex }); } catch (_) { /* menyusul saat ensureJoined */ }

        const text = encodeGroupKey({
            topic: group.topic, epoch: res.epoch, keyHex: res.keyHex, members: res.remaining,
        });
        let sent = 0;
        for (const m of res.remaining) {
            if (m === myId()) continue;
            try {
                const dm = await svc.topicFor(myId(), m);
                await hub.conversations.ensureJoinedTopic(dm, [myId(), m]);
                await svc.send(dm, text, null, m); sent++; // dual-carry: kunci wajib sampai
            } catch (_) { /* satu gagal tak menghentikan sisanya */ }
        }
        return { rotated: true, sent, epoch: res.epoch };
    }

    /**
     * Kunci grup baru dari peer. DITOLAK kecuali pengirimnya masih tercatat sebagai anggota
     * grup itu — tanpa syarat ini, kontak mana pun yang tahu topic (mis. bekas anggota) bisa
     * mengirim `dchat:groupkey:` dan memaksa seluruh grup pindah ke kunci yang ia kuasai.
     * Epoch mundur ditolak di `mergeGroupKey`.
     */
    async function acceptGroupKey(payload, fromPeer) {
        if (!payload?.topic || !fromPeer) return false;
        const g = groups.find((x) => x.topic === payload.topic);
        if (!g) return false;
        const anggota = new Set([...(g.members || []), myId()]);
        if (!anggota.has(fromPeer)) {
            toast?.('Kunci grup dari peer yang bukan anggota — diabaikan');
            return false;
        }
        if (!mergeGroupKey(myId(), payload)) return false;
        groups = loadGroups(myId());

        const updated = groups.find((x) => x.topic === payload.topic);
        // Anggota yang dikeluarkan pengirim ikut dicabut di sini supaya daftar anggota tak
        // menyimpang antar node — pengirimnya otoritatif atas rotasi yang ia lakukan.
        if (Array.isArray(payload.members) && payload.members.length) {
            const tersisa = new Set([...payload.members, fromPeer]);
            updated.members = (updated.members || []).filter((m) => m === myId() || tersisa.has(m));
            saveGroups(myId(), groups);
        }
        for (const k of [...groupKeys(updated)].reverse()) {
            try { await svc.setDocKey(payload.topic, { keyHex: k.hex }); } catch (_) { /* menyusul */ }
        }
        return true;
    }

    return {
        get groups() { return groups; },
        boot, createGroup, acceptInvite, removeGroupLocal, inviteToGroup,
        removeMember, acceptGroupKey,
    };
}
