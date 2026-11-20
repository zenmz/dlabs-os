import { groupKeys, setKeys } from './groups.js';

const TITLE_MAX = 120;

function queueKey(myId) {
    return `dchatv2.groupsync.${myId || 'anon'}`;
}

/** Shape accepted by `PUT /groups/{topic}`. */
export function toWire(g) {
    return {
        id: g.id,
        title: (g.title || 'Grup tanpa nama').slice(0, TITLE_MAX),
        members: (g.members || []).filter(Boolean),
        admins: (g.admins || []).filter(Boolean),
        avatar: g.avatar || null,
        keyRotatedAt: Number.isFinite(g.keyRotatedAt) ? g.keyRotatedAt : 0,
        keys: groupKeys(g),
        createdAt: Number.isFinite(g.createdAt) ? g.createdAt : 0,
        updatedAt: Number.isFinite(g.updatedAt) ? g.updatedAt : 0,
    };
}

function canonical(g) {
    const w = toWire(g);
    return JSON.stringify([w.id, w.title, w.members, w.admins, w.avatar, w.keyRotatedAt, w.keys]);
}

// Keys are always unioned; everything else follows whichever copy changed last.
export function mergeGroup(local, remote) {
    if (!local) return remote;
    if (!remote) return local;
    const base = (remote.updatedAt ?? 0) > (local.updatedAt ?? 0) ? remote : local;
    const merged = { ...base };
    const keys = groupKeys(local);
    for (const k of groupKeys(remote)) if (!keys.some((x) => x.hex === k.hex)) keys.push(k);
    if (keys.length) setKeys(merged, keys);
    const created = [local.createdAt, remote.createdAt].filter((x) => Number.isFinite(x) && x > 0);
    if (created.length) merged.createdAt = Math.min(...created);
    const rotated = Math.max(local.keyRotatedAt || 0, remote.keyRotatedAt || 0);
    if (rotated) merged.keyRotatedAt = rotated;
    return merged;
}

/** Local order first, node-only groups appended; `push` lists topics the node is behind on. */
export function mergeGroupLists(local, remote) {
    const remoteBy = new Map((remote || []).map((g) => [g.topic, g]));
    const merged = [];
    const push = [];
    for (const l of local || []) {
        const r = remoteBy.get(l.topic);
        remoteBy.delete(l.topic);
        const m = mergeGroup(l, r);
        merged.push(m);
        if (!r || canonical(m) !== canonical(r)) push.push(m.topic);
    }
    for (const r of remoteBy.values()) merged.push(r);
    return { merged, push };
}

export function readQueue(myId) {
    try {
        const q = JSON.parse(localStorage.getItem(queueKey(myId)) || 'null');
        return { dirty: Array.isArray(q?.dirty) ? q.dirty : [], deleted: Array.isArray(q?.deleted) ? q.deleted : [] };
    } catch (_) {
        return { dirty: [], deleted: [] };
    }
}

export function writeQueue(myId, q) {
    try { localStorage.setItem(queueKey(myId), JSON.stringify(q)); } catch (_) { /* coba lagi di boot berikutnya */ }
}

// A later save cancels an earlier delete of the same topic, and the other way round.
export function enqueue(q, { changed = [], removed = [] }) {
    const dirty = new Set(q.dirty);
    const deleted = new Set(q.deleted);
    for (const t of changed) { dirty.add(t); deleted.delete(t); }
    for (const t of removed) { deleted.add(t); dirty.delete(t); }
    return { dirty: [...dirty], deleted: [...deleted] };
}
