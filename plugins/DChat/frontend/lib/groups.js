// Penyimpanan grup lokal (per identitas). Grup = percakapan banyak-anggota di satu topic
// gossip acak. UI-first: daftar grup di localStorage; daemon hanya perlu join(topic, members)
// + send(topic). Undang lintas-perangkat dikirim sbg pesan 1:1 ber-sentinel dchat:invite.
// Format keyHex/topic WAJIB dipertahankan (kontrak wire `dchat` — dipakai peer lain).

function key(myId) {
    return `dchatv2.groups.${myId || 'anon'}`;
}

/** Topic grup = 32 byte acak hex (unik, tak bisa ditebak dari anggota). */
export function genGroupTopic() {
    const b = new Uint8Array(32);
    crypto.getRandomValues(b);
    return [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
}

/**
 * Kunci enkripsi grup = 32 byte acak hex (simetris). Berbeda dari topic: topic itu ID gossip
 * publik, keyHex itu RAHASIA yang cuma disebar ke anggota lewat undangan (pesan 1:1 terenkripsi
 * ECDH). Daemon pakai keyHex ini di setKey({keyHex}) → enkripsi value-level pesan grup.
 */
export function genGroupKey() {
    const b = new Uint8Array(32);
    crypto.getRandomValues(b);
    return [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
}

export function loadGroups(myId) {
    try {
        const raw = localStorage.getItem(key(myId));
        const arr = raw ? JSON.parse(raw) : [];
        return Array.isArray(arr) ? arr : [];
    } catch (_) {
        return [];
    }
}

export function saveGroups(myId, groups) {
    try {
        localStorage.setItem(key(myId), JSON.stringify(groups));
    } catch (_) {
        /* storage penuh / diblokir — abaikan, grup tetap ada di memori sesi ini */
    }
}

const HEX32 = /^[0-9a-f]{64}$/;

/**
 * Riwayat kunci grup, TERBARU DI DEPAN: `[{hex, epoch}]`.
 *
 * Kenapa riwayat dan bukan satu kunci: mengeluarkan anggota berarti merotasi kunci, sementara
 * doc CRDT grup menyimpan pesan lama apa adanya — selamanya terenkripsi dengan kunci saat itu.
 * Tanpa menyimpan kunci lama, satu kali mengeluarkan orang membuat seluruh percakapan
 * sebelumnya tak terbaca oleh semua yang tersisa.
 *
 * Grup lama (cuma punya `keyHex`) dinormalkan ke epoch 0 — tak ada migrasi yang perlu ditulis
 * ke disk, cukup dibaca begini di mana-mana.
 */
export function groupKeys(g) {
    const out = [];
    const seen = new Set();
    for (const k of Array.isArray(g?.keys) ? g.keys : []) {
        const hex = typeof k?.hex === 'string' ? k.hex : null;
        if (!HEX32.test(hex || '') || seen.has(hex)) continue;
        seen.add(hex);
        out.push({ hex, epoch: Number.isFinite(k.epoch) ? k.epoch : 0 });
    }
    if (HEX32.test(g?.keyHex || '') && !seen.has(g.keyHex)) {
        out.push({ hex: g.keyHex, epoch: Number.isFinite(g.epoch) ? g.epoch : 0 });
    }
    return out.sort((a, b) => b.epoch - a.epoch);
}

/** Epoch kunci yang sedang berlaku (0 untuk grup lama yang belum pernah dirotasi). */
export function currentEpoch(g) {
    return groupKeys(g)[0]?.epoch ?? 0;
}

/**
 * Berapa kunci lama yang ikut disimpan. WAJIB sama dengan `MAX_TOPIC_KEYS` di
 * `daemons/p2p/src/state.rs` — kernel memegang kunci di memori dan memotong kelebihannya, jadi
 * kunci yang disimpan di sini melebihi batas kernel tak akan pernah bisa membuka apa pun
 * (tersimpan di localStorage, hilang diam-diam saat dipakai).
 */
const MAX_KEYS = 64;

/** Tulis balik riwayat kunci ke bentuk tersimpan; `keyHex`/`epoch` = cermin kunci terbaru. */
function setKeys(g, keys) {
    const sorted = [...keys].sort((a, b) => b.epoch - a.epoch).slice(0, MAX_KEYS);
    g.keys = sorted;
    g.keyHex = sorted[0]?.hex;
    g.epoch = sorted[0]?.epoch ?? 0;
}

export function addGroup(myId, { title, members }) {
    const groups = loadGroups(myId);
    const g = {
        id: 'g-' + genGroupTopic().slice(0, 12),
        title: title.trim() || 'Grup tanpa nama',
        members: members.filter(Boolean),
        topic: genGroupTopic(),
        keyHex: genGroupKey(),
        createdAt: Date.now(),
    };
    setKeys(g, [{ hex: g.keyHex, epoch: 0 }]);
    groups.push(g);
    saveGroups(myId, groups);
    return g;
}

/**
 * Buang satu anggota LALU rotasi kunci — dua hal ini sengaja satu operasi. Memisahkannya
 * membuka jendela di mana anggota sudah "keluar" di layar tapi kunci yang ia pegang masih
 * membuka pesan berikutnya, dan jendela itu tak punya batas waktu yang jelas.
 *
 * Mengembalikan `{ group, keyHex, epoch, remaining }` (null kalau grup/anggota tak ada) —
 * pemanggil yang mengirimkan kunci baru ke `remaining`.
 */
export function removeMemberAndRotate(myId, topic, memberId) {
    const groups = loadGroups(myId);
    const g = groups.find((x) => x.topic === topic);
    if (!g || !memberId) return null;

    g.members = (g.members || []).filter((m) => m !== memberId);
    const hex = genGroupKey();
    const epoch = currentEpoch(g) + 1;
    setKeys(g, [{ hex, epoch }, ...groupKeys(g)]);
    saveGroups(myId, groups);

    return { group: g, keyHex: hex, epoch, remaining: [...g.members] };
}

/**
 * Terima kunci grup dari peer (rotasi). Diterima HANYA kalau epoch-nya lebih tinggi dari yang
 * dipegang — kunci lama yang datang telat (mailbox menyusul, undangan lama dibuka ulang) tak
 * boleh menurunkan grup ke epoch sebelumnya dan membuat pesan terbaru tak terbaca.
 *
 * Verifikasi bahwa PENGIRIMNYA memang anggota grup dilakukan pemanggil (store), karena di sini
 * tak ada akses ke identitas pengirim pesan.
 */
export function mergeGroupKey(myId, { topic, keyHex, epoch }) {
    if (!HEX32.test(topic || '') || !HEX32.test(keyHex || '')) return null;
    const ep = Number.isFinite(epoch) ? epoch : null;
    if (ep === null) return null;

    const groups = loadGroups(myId);
    const g = groups.find((x) => x.topic === topic);
    if (!g) return null;
    if (ep <= currentEpoch(g)) return null;

    setKeys(g, [{ hex: keyHex, epoch: ep }, ...groupKeys(g)]);
    saveGroups(myId, groups);
    return g;
}

export function removeGroup(myId, id) {
    const groups = loadGroups(myId).filter((g) => g.id !== id);
    saveGroups(myId, groups);
    return groups;
}

/**
 * Simpan/segarkan grup dari UNDANGAN (topic dari pengundang, bukan acak) — dedup by topic.
 * `members` = daftar peserta LAIN (tanpa diri sendiri). Idempoten (undangan bisa datang ulang).
 */
export function upsertGroupByTopic(myId, { title, members, topic, keyHex, keys }) {
    if (!HEX32.test(topic || '')) return null;
    const validKey = HEX32.test(keyHex || '') ? keyHex : null;
    // Undangan versi baru membawa SELURUH riwayat kunci supaya penerima bisa membaca percakapan
    // sebelum ia bergabung. Undangan dari peer lama cuma membawa `keyHex` — itu tetap sah,
    // diperlakukan sebagai epoch 0.
    const fromInvite = groupKeys({ keys, keyHex: validKey });
    const groups = loadGroups(myId);
    const clean = (members || []).filter(Boolean);
    const existing = groups.find((g) => g.topic === topic);
    if (existing) {
        if (title && title.trim()) existing.title = title.trim();
        existing.members = Array.from(new Set([...(existing.members || []), ...clean]));
        // Gabungkan kunci yang belum dikenal. Dulu di sini `if (validKey && !existing.keyHex)` —
        // kunci baru DIABAIKAN diam-diam kalau grup sudah punya satu, jadi rotasi apa pun tak
        // akan pernah sampai ke penerima. Sekarang riwayat digabung dan epoch tertinggi yang
        // menang; kunci lama tetap disimpan supaya pesan lama tak jadi sampah di layar.
        const gabungan = groupKeys(existing);
        for (const k of fromInvite) {
            if (!gabungan.some((x) => x.hex === k.hex)) gabungan.push(k);
        }
        if (gabungan.length) setKeys(existing, gabungan);
        saveGroups(myId, groups);
        return existing;
    }
    const g = {
        id: 'g-' + topic.slice(0, 12),
        title: (title || '').trim() || 'Grup tanpa nama',
        members: clean,
        topic,
        keyHex: validKey || undefined,
        createdAt: Date.now(),
    };
    if (fromInvite.length) setKeys(g, fromInvite);
    groups.push(g);
    saveGroups(myId, groups);
    return g;
}
