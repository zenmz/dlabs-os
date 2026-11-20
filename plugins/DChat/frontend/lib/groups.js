// Local group storage (per identity). A group is a multi-member conversation on one random gossip topic; the group list lives in localStorage and the daemon only needs join(topic, members) + send(topic). Cross-device invites are 1:1 messages with the dchat:invite sentinel.
// The keyHex/topic formats are part of the `dchat` wire contract shared with other peers; do not change them.

function key(myId) {
    return `dchatv2.groups.${myId || 'anon'}`;
}

/** Group topic = 32 random bytes hex (unique, not guessable from members). */
export function genGroupTopic() {
    const b = new Uint8Array(32);
    crypto.getRandomValues(b);
    return [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
}

/** Group encryption key = 32 random bytes hex (symmetric). Unlike the topic (a public gossip id), keyHex is SECRET and only reaches members via the invite (ECDH-encrypted 1:1 message). */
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
        /* storage full or blocked: ignore, the group stays in memory for this session */
    }
}

const HEX32 = /^[0-9a-f]{64}$/;

/** Group key history, NEWEST FIRST: `[{hex, epoch}]`. A history rather than one key because removing a member rotates the key while the CRDT doc keeps old messages encrypted under the key of the time; without old keys one removal makes all earlier conversation unreadable. Legacy groups (only `keyHex`) normalize to epoch 0, so no on-disk migration is needed. */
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

/** How many old keys are kept; MUST equal `MAX_TOPIC_KEYS` in `daemons/p2p/src/state.rs` — the kernel truncates extras, so keys beyond its limit could never open anything. */
const MAX_KEYS = 64;

/** Write the key history back to its stored shape; `keyHex`/`epoch` mirror the newest key. */
function setKeys(g, keys) {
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
        topic: genGroupTopic(),
        keyHex: genGroupKey(),
        createdAt: Date.now(),
    };
    setKeys(g, [{ hex: g.keyHex, epoch: 0 }]);
    groups.push(g);
    saveGroups(myId, groups);
    return g;
}

/*
 * Remove a member THEN rotate the key, deliberately one operation: separating them opens a window where the member is gone on screen but their key still opens later messages.
 * Returns `{ group, keyHex, epoch, remaining }` (null when group/member is missing); the caller sends the new key to `remaining`.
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

/** Accept a group key from a peer (rotation) ONLY when its epoch is higher than the held one, so a late old key (catching-up mailbox, reopened old invite) cannot downgrade the group and make new messages unreadable. Verifying that the SENDER is a group member is the caller's (store) job: no sender identity here. */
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

/** Save/refresh a group from an INVITE (topic from the inviter, not random); dedup by topic. `members` = the OTHER participants (without self). Idempotent: invites can arrive again. */
export function upsertGroupByTopic(myId, { title, members, topic, keyHex, keys, t }) {
    if (!HEX32.test(topic || '')) return null;
    const validKey = HEX32.test(keyHex || '') ? keyHex : null;
    // A new-version invite carries the WHOLE key history so the receiver can read the conversation from before joining; an old-peer invite carries only `keyHex`, still valid, treated as epoch 0.
    const fromInvite = groupKeys({ keys, keyHex: validKey });
    const groups = loadGroups(myId);
    const clean = (members || []).filter(Boolean);
    const existing = groups.find((g) => g.topic === topic);
    if (existing) {
        if (title && title.trim()) existing.title = title.trim();
        existing.members = Array.from(new Set([...(existing.members || []), ...clean]));
        // Merge unknown keys; the highest epoch wins and old keys stay so old messages do not turn into garbage.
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
        topic,
        keyHex: validKey || undefined,
        createdAt: Date.now(),
    };
    if (fromInvite.length) setKeys(g, fromInvite);
    groups.push(g);
    saveGroups(myId, groups);
    return g;
}
