// Group system messages (membership, admins, name, photo). The value keeps a readable `text`,
// so peers without this feature show it as an ordinary message instead of a raw sentinel.

const HEX32 = /^[0-9a-f]{64}$/;
const WITH_MEMBERS = new Set(['add', 'remove', 'promote', 'demote']);

const ids = (list) => (Array.isArray(list) ? [...new Set(list.filter((m) => HEX32.test(m)))] : []);

export const TITLE_MAX = 120;
export const AVATAR_MAX = 64 * 1024;
const AVATAR_RE = /^data:image\/(jpeg|png|webp);base64,[A-Za-z0-9+/=]+$/;

/** Validated system payload from a message value, or null. */
export function parseSys(val) {
    const s = val?.sys;
    if (!s || typeof s.type !== 'string') return null;
    if (s.type === 'create') return { type: 'create', members: ids(s.members) };
    if (s.type === 'leave') return { type: 'leave', members: [] };
    if (s.type === 'rename') {
        const title = typeof s.title === 'string' ? s.title.trim().slice(0, TITLE_MAX) : '';
        return title ? { type: 'rename', members: [], title } : null;
    }
    if (s.type === 'avatar') {
        if (s.image === null) return { type: 'avatar', members: [], image: null };
        const ok = typeof s.image === 'string' && s.image.length <= AVATAR_MAX && AVATAR_RE.test(s.image);
        return ok ? { type: 'avatar', members: [], image: s.image } : null;
    }
    if (!WITH_MEMBERS.has(s.type)) return null;
    const members = ids(s.members);
    return members.length ? { type: s.type, members } : null;
}

function joinNames(names, and = ' dan ') {
    if (names.length <= 1) return names[0] || '';
    return names.slice(0, -1).join(', ') + and + names[names.length - 1];
}

// Wire text is Indonesian by protocol: peers without this feature show it verbatim.
const PHRASES = {
    create: () => 'membuat grup',
    add: (n) => `menambahkan ${n}`,
    remove: (n) => `mengeluarkan ${n}`,
    promote: (n) => `menjadikan ${n} admin`,
    demote: (n) => `mencabut admin ${n}`,
    leave: () => 'keluar dari grup',
    rename: (_, sys) => `mengganti nama grup jadi "${sys.title}"`,
    avatar: (_, sys) => (sys.image ? 'mengganti foto grup' : 'menghapus foto grup'),
};
const WIRE_ICON = { create: '✨', add: '➕', remove: '➖', promote: '⭐', demote: '☆', leave: '🚪', rename: '✏️', avatar: '🖼️' };

/** Text stored on the wire, written from the sender's point of view without a subject. */
export function sysWireText(sys, nameOf) {
    const n = joinNames(sys.members.map(nameOf));
    const tail = sys.type === 'add' ? ' ke grup' : sys.type === 'remove' ? ' dari grup' : '';
    return `${WIRE_ICON[sys.type] || ''} ${PHRASES[sys.type](n, sys)}${tail}`.trim();
}

/** Line shown in the thread for the reader, translated through `t`, e.g. "You added Ani". */
export function sysLabel(sys, author, myId, nameOf, t) {
    const who = (id) => (id === myId ? t('ui.sys.you') : nameOf(id));
    const actor = author === myId ? t('ui.sys.youActor') : nameOf(author);
    const names = joinNames(sys.members.map(who), t('ui.sys.and'));
    return t(`ui.sys.${sys.type === 'avatar' && !sys.image ? 'avatarRemoved' : sys.type}`, { actor, names, title: sys.title });
}

// Replayed from the doc's system messages so every node agrees; null = pre-admin group that keeps the open rules.
export function foldMembership(events, myId) {
    const sorted = [...(events || [])]
        .filter((e) => e?.sys && HEX32.test(e.author || '') && Number.isFinite(e.ts))
        .sort((a, b) => a.ts - b.ts || (a.author < b.author ? -1 : a.author > b.author ? 1 : 0));
    const start = sorted.findIndex((e) => e.sys.type === 'create');
    if (start < 0) return null;

    const creator = sorted[start].author;
    let order = [...new Set([creator, ...sorted[start].sys.members])];
    const admins = new Set([creator]);
    let title = null;
    let avatar;
    const leaves = [];

    for (const e of sorted.slice(start + 1)) {
        const { type, members = [] } = e.sys;
        if (!order.includes(e.author)) continue;
        if (type === 'leave') {
            order = order.filter((m) => m !== e.author);
            admins.delete(e.author);
            leaves.push({ author: e.author, ts: e.ts });
        } else if (type === 'rename') {
            title = e.sys.title;
        } else if (type === 'avatar') {
            avatar = e.sys.image;
        } else if (!admins.has(e.author)) {
            continue;
        } else if (type === 'add') {
            for (const m of members) if (!order.includes(m)) order.push(m);
        } else if (type === 'remove') {
            const out = new Set(members.filter((m) => m !== e.author));
            order = order.filter((m) => !out.has(m));
            for (const m of out) admins.delete(m);
        } else if (type === 'promote') {
            for (const m of members) if (order.includes(m)) admins.add(m);
        } else if (type === 'demote') {
            for (const m of members) admins.delete(m);
        }
        // A group never ends up without an admin: the longest-standing member takes over.
        if (!order.some((m) => admins.has(m)) && order.length) admins.add(order[0]);
    }

    return {
        creator,
        members: order,
        admins: order.filter((m) => admins.has(m)),
        isMember: order.includes(myId),
        title,
        avatar,
        leaves,
    };
}

/** Member list after applying `sys`; the local node never removes itself. */
export function applySys(members, sys, myId) {
    const set = new Set(members || []);
    if (sys.type !== 'add' && sys.type !== 'remove') return [...set];
    for (const m of sys.members) {
        if (m === myId) continue;
        if (sys.type === 'add') set.add(m);
        else set.delete(m);
    }
    return [...set];
}

/** Run `fn` over `items` with at most `limit` in flight; results keep input order. */
export async function mapLimit(items, limit, fn) {
    const out = new Array(items.length);
    let next = 0;
    const worker = async () => {
        while (next < items.length) {
            const i = next++;
            out[i] = await fn(items[i], i);
        }
    };
    await Promise.all(Array.from({ length: Math.min(limit, items.length) }, worker));
    return out;
}
