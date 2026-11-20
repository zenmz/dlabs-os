// Penyimpanan grup lokal (per identitas). Grup = percakapan banyak-anggota di satu topic
// gossip acak. UI-first: daftar grup di localStorage; daemon hanya perlu join(topic, members)
// + send(topic). Undang lintas-perangkat dikirim sbg pesan 1:1 ber-sentinel dchat:invite.
// Format keyHex/topic adalah kontrak wire `dchat` yang dipakai peer lain; jangan diubah.

function key(myId) {
    return `dchatv2.groups.${myId || 'anon'}`;
}

/** Topic grup = 32 byte acak hex. */
export function genGroupTopic() {
    const b = new Uint8Array(32);
    crypto.getRandomValues(b);
    return [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
}

/** Kunci enkripsi grup = 32 byte acak hex (simetris); rahasia, hanya disebar ke anggota lewat undangan 1:1. */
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

const sinks = new Set();
// The store forwards saved changes to the node, which keeps this module free of network code.
export function addGroupsSink(fn) {
    sinks.add(fn);
    return () => sinks.delete(fn);
}

function fingerprint(g) {
    const { updatedAt: _ignored, ...rest } = g;
    return JSON.stringify(rest);
}

// `stamp: false` keeps the node copy's updatedAt; `silent` skips the sink when the node already holds this state.
export function saveGroups(myId, groups, { stamp = true, silent = false } = {}) {
    const before = new Map(loadGroups(myId).map((g) => [g.topic, fingerprint(g)]));
    const changed = [];
    for (const g of groups) {
        if (before.get(g.topic) === fingerprint(g)) continue;
        if (stamp) g.updatedAt = Date.now();
        changed.push(g.topic);
    }
    const kept = new Set(groups.map((g) => g.topic));
    const removed = [...before.keys()].filter((t) => !kept.has(t));
    try {
        localStorage.setItem(key(myId), JSON.stringify(groups));
    } catch (_) {
        /* storage full or blocked: ignore, the group stays in memory for this session */
    }
    if (silent || !(changed.length || removed.length)) return;
    for (const fn of sinks) fn(myId, { changed, removed });
}

const HEX32 = /^[0-9a-f]{64}$/;

/**
 * Riwayat kunci grup, terbaru di depan: `[{hex, epoch}]`. Kunci lama tidak boleh dibuang saat
 * rotasi karena pesan lama di doc tetap terenkripsi dengan kunci saat itu. Grup yang cuma punya
 * `keyHex` dibaca sebagai epoch 0.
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

/** Current key epoch (0 for legacy groups never rotated). */
export function currentEpoch(g) {
    return groupKeys(g)[0]?.epoch ?? 0;
}

/** Batas kunci yang disimpan; mesti sama dengan `MAX_TOPIC_KEYS` di `daemons/p2p/src/state.rs` (kernel memotong kelebihannya). */
const MAX_KEYS = 64;

/** Tulis balik riwayat kunci ke bentuk tersimpan; `keyHex`/`epoch` = cermin kunci terbaru. */
export function setKeys(g, keys) {
    const sorted = [...keys].sort((a, b) => b.epoch - a.epoch).slice(0, MAX_KEYS);
    g.keys = sorted;
    g.keyHex = sorted[0]?.hex;
    g.epoch = sorted[0]?.epoch ?? 0;
}

export function addGroup(myId, { title, members, t }) {
    const groups = loadGroups(myId);
    const g = {
        id: 'g-' + genGroupTopic().slice(0, 12),
        title: title.trim() || t?.('group.untitled') || '',
        members: members.filter(Boolean),
        admins: [myId],
        topic: genGroupTopic(),
        keyHex: genGroupKey(),
        createdAt: Date.now(),
        keyRotatedAt: Date.now(),
    };
    setKeys(g, [{ hex: g.keyHex, epoch: 0 }]);
    groups.push(g);
    saveGroups(myId, groups);
    return g;
}

/**
 * Buang satu anggota lalu rotasi kunci, dalam satu operasi. Mengembalikan
 * `{ group, keyHex, epoch, remaining }` (null kalau grup/anggota tak ada); pemanggil
 * mengirim kunci baru ke `remaining`.
 */
export function removeMemberAndRotate(myId, topic, memberId) {
    const groups = loadGroups(myId);
    const g = groups.find((x) => x.topic === topic);
    if (!g || !memberId) return null;

    g.members = (g.members || []).filter((m) => m !== memberId);
    const hex = genGroupKey();
    const epoch = currentEpoch(g) + 1;
    setKeys(g, [{ hex, epoch }, ...groupKeys(g)]);
    g.keyRotatedAt = Date.now();
    saveGroups(myId, groups);

    return { group: g, keyHex: hex, epoch, remaining: [...g.members] };
}

/**
 * Terima kunci grup dari peer (rotasi), hanya kalau epoch-nya lebih tinggi; epoch tidak boleh mundur.
 * Pemanggil (store) yang memverifikasi pengirimnya anggota grup.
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
    g.keyRotatedAt = Date.now();
    saveGroups(myId, groups);
    return g;
}

/** Replace the member list of one group; returns the saved group or null. */
export function setMembers(myId, topic, members) {
    return patchGroup(myId, topic, { members });
}

/** Overwrite `members`, `admins`, `title`, `avatar` and/or `inactive`; saves only when something changed. */
export function patchGroup(myId, topic, patch) {
    const groups = loadGroups(myId);
    const g = groups.find((x) => x.topic === topic);
    if (!g) return null;
    const next = { ...g };
    if (patch.members) next.members = patch.members.filter((m) => m && m !== myId);
    if (patch.admins) next.admins = patch.admins.filter((m) => HEX32.test(m));
    if ('inactive' in patch) next.inactive = !!patch.inactive;
    if (patch.title) next.title = patch.title;
    if ('avatar' in patch) next.avatar = patch.avatar || null;
    if (JSON.stringify(next) === JSON.stringify(g)) return g;
    Object.assign(g, next);
    saveGroups(myId, groups);
    return g;
}

/** Groups with an admin list follow admin rules; older groups stay open to every member. */
export function isAdminMode(g) {
    return Array.isArray(g?.admins) && g.admins.length > 0;
}

/** Whether `id` may add, remove or promote members in `g`. */
export function canManage(g, id) {
    return isAdminMode(g) ? g.admins.includes(id) : true;
}

export function removeGroup(myId, id) {
    const groups = loadGroups(myId).filter((g) => g.id !== id);
    saveGroups(myId, groups);
    return groups;
}

/** Simpan atau segarkan grup dari undangan, dedup by topic; idempoten. `members` = peserta lain (tanpa diri sendiri). */
export function upsertGroupByTopic(myId, { title, members, topic, keyHex, keys, admins }) {
    if (!HEX32.test(topic || '')) return null;
    const validKey = HEX32.test(keyHex || '') ? keyHex : null;
    // Undangan peer lama cuma membawa `keyHex`; diperlakukan sebagai epoch 0.
    const fromInvite = groupKeys({ keys, keyHex: validKey });
    const groups = loadGroups(myId);
    const clean = (members || []).filter(Boolean);
    const existing = groups.find((g) => g.topic === topic);
    if (existing) {
        if (title && title.trim()) existing.title = title.trim();
        existing.members = Array.from(new Set([...(existing.members || []), ...clean]));
        // Gabungkan kunci yang belum dikenal; epoch tertinggi menang, kunci lama tetap disimpan.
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
        title: (title || '').trim() || t?.('group.untitled') || '',
        members: clean,
        admins: (admins || []).filter((a) => HEX32.test(a)),
        topic,
        keyHex: validKey || undefined,
        createdAt: Date.now(),
        keyRotatedAt: Date.now(),
    };
    if (fromInvite.length) setKeys(g, fromInvite);
    groups.push(g);
    saveGroups(myId, groups);
    return g;
}
