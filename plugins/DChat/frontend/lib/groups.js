// Local group storage (per identity). A group = a multi-member conversation on one random gossip topic.
// UI-first: the group list lives in localStorage; the daemon only needs join(topic, members) + send(topic).
// Cross-device invites go as 1:1 messages with the dchat:invite sentinel.
// The keyHex/topic formats are the `dchat` wire contract shared with other peers; do not change.

function key(myId) {
    return `dchatv2.groups.${myId || 'anon'}`;
}

/** Group topic = 32 random bytes, hex. */
export function genGroupTopic() {
    const b = new Uint8Array(32);
    crypto.getRandomValues(b);
    return [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
}

/** Group encryption key = 32 random bytes, hex (symmetric); secret, spread to members only via 1:1 invites. */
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
 * Group key history, newest first: `[{hex, epoch}]`. Old keys must not be dropped on rotation because old
 * messages in the doc stay encrypted with the key of their time. A group with only `keyHex` reads as epoch 0.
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

/** Cap on stored keys; must equal `MAX_TOPIC_KEYS` in `daemons/p2p/src/state.rs` (the kernel trims the excess). */
const MAX_KEYS = 64;

/** Write the key history back to its stored shape; `keyHex`/`epoch` mirror the newest key. */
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
 * Rotate the key, removing `memberId` in the same operation when given. Returns `{ group, keyHex, epoch, remaining }`
 * (null if the group/member is missing); the caller sends the new key to `remaining`.
 */
export function removeMemberAndRotate(myId, topic, memberId = null) {
    const groups = loadGroups(myId);
    const g = groups.find((x) => x.topic === topic);
    if (!g) return null;

    g.members = (g.members || []).filter((m) => m !== memberId);
    const hex = genGroupKey();
    const epoch = currentEpoch(g) + 1;
    setKeys(g, [{ hex, epoch }, ...groupKeys(g)]);
    g.keyRotatedAt = Date.now();
    saveGroups(myId, groups);

    return { group: g, keyHex: hex, epoch, remaining: [...g.members] };
}

/**
 * Accept a group key from a peer (rotation), only if its epoch is higher; an epoch may not go backwards.
 * The caller (store) verifies that the sender is a group member.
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

/** Save or refresh a group from an invite, deduped by topic; idempotent. `members` = the other participants (without self). */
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
        // Merge unknown keys; the highest epoch wins, old keys are kept.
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
