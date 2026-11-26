// stores/groups.svelte.js — local group list + lifecycle (create/invite/accept/delete).
// A group is a frontend construct (localStorage as cache, copy on the node via /groups); an invite is a 1:1 message
// with the dchat:invite sentinel carrying keyHex. deps: { svc, toast, hub, api } — hub.identity.myId,
// hub.conversations.joinAllKnown (late-bound).
//
// localStorage namespace `dchatv2.groups.*` (lib/groups.js), seeded once from `dchat.groups.*` if still empty;
// the namespace must not change (see contacts.svelte.js).

import {
    loadGroups, addGroup, removeGroup, upsertGroupByTopic, saveGroups,
    groupKeys, removeMemberAndRotate, mergeGroupKey, setMembers, addGroupsSink,
    patchGroup, isAdminMode, canManage,
} from '../lib/groups.js';
import { mergeGroupLists, toWire, readQueue, writeQueue, enqueue } from '../lib/groupsync.js';
import { applySys, sysWireText, mapLimit, foldMembership, TITLE_MAX } from '../lib/groupsys.js';
import { encodeInvite } from '../lib/invites.js';
import { encodeGroupKey } from '../lib/groupkeys.js';
import { tSync } from '@dlabsos/i18n';

const tr = (key, params) => tSync(key, params, 'dchat');

export function createGroupsStore({ svc, toast, hub, api = null }) {
    const myId = () => hub.identity.myId;
    let groups = $state([]);

    // — copy on the node: localStorage stays the cache, unsent changes queue in localStorage —
    const touched = new Set();
    let flushing = null;
    let flushAgain = false;

    function onSaved(id, ev) {
        if (id !== myId()) return;
        writeQueue(id, enqueue(readQueue(id), ev));
        for (const t of [...ev.changed, ...ev.removed]) touched.add(t);
        flush();
    }
    let removeSink = null;

    async function flushOnce(id) {
        touched.clear();
        const q = readQueue(id);
        const current = new Map(loadGroups(id).map((g) => [g.topic, g]));
        const done = new Set();
        for (const topic of q.dirty) {
            const g = current.get(topic);
            try {
                if (g) await api.saveGroup(topic, toWire(g));
                done.add(topic);
            } catch (_) { /* tetap di antrean, dicoba lagi di perubahan atau boot berikutnya */ }
        }
        for (const topic of q.deleted) {
            try { await api.deleteGroup(topic); done.add(topic); } catch (_) { /* tetap di antrean */ }
        }
        // A topic changed again while its request was in flight stays queued for the next pass.
        const latest = readQueue(id);
        const keep = (t) => !done.has(t) || touched.has(t);
        writeQueue(id, { dirty: latest.dirty.filter(keep), deleted: latest.deleted.filter(keep) });
        return touched.size > 0;
    }

    async function flush() {
        if (!api || !myId()) return;
        if (flushing) { flushAgain = true; return; }
        flushing = (async () => {
            let again = true;
            while (again) {
                flushAgain = false;
                const touchedDuringPass = await flushOnce(myId());
                again = flushAgain || touchedDuringPass;
            }
        })();
        try { await flushing; } finally { flushing = null; }
    }

    // Groups only the node knows about (cleared browser data, another browser) come back here.
    async function syncWithNode() {
        if (!api) return;
        const id = myId();
        if (!id) return;
        await flush();
        let remote;
        try { remote = (await api.groups())?.groups; } catch (_) { return; }
        if (!Array.isArray(remote) || id !== myId()) return;
        const local = loadGroups(id);
        const { merged, push } = mergeGroupLists(local, remote);
        saveGroups(id, merged, { stamp: false, silent: true });
        groups = loadGroups(id);
        if (push.length) {
            writeQueue(id, enqueue(readQueue(id), { changed: push }));
            flush();
        }
        if (merged.length > local.length) hub.conversations.joinAllKnown();
    }

    function boot() {
        removeSink ??= addGroupsSink(onSaved);
        const id = myId();
        let g = loadGroups(id);
        // Seed once from the old key when this namespace is still empty (read only).
        if (!g.length) {
            try {
                const raw = localStorage.getItem(`dchat.groups.${id || 'anon'}`);
                const legacy = raw ? JSON.parse(raw) : [];
                if (Array.isArray(legacy) && legacy.length) { saveGroups(id, legacy); g = legacy; }
            } catch (_) {}
        }
        groups = g;
        syncWithNode();
    }

    function stop() {
        removeSink?.();
        removeSink = null;
    }

    function createGroup({ title, members }) {
        const g = addGroup(myId(), { title, members, t: tr });
        groups = loadGroups(myId());
        // The opening message is what makes the creator admin on every node, so it waits for the group key.
        hub.conversations.joinAllKnown().then(() => announce(g, { type: 'create', members: g.members }));
        return g;
    }
    function acceptInvite(inv, from = null) {
        const existing = groups.find((x) => x.topic === inv.topic);
        if (existing && from && from !== myId() && !canManage(existing, from)) {
            toast?.({ message: tr('store.inviteNotFromAdmin'), variant: 'warn' });
            hub.conversations.joinAllKnown();
            return;
        }
        upsertGroupByTopic(myId(), {
            title: inv.title, members: inv.members.filter((x) => x !== myId()),
            topic: inv.topic, keyHex: inv.keyHex, keys: inv.keys, admins: inv.admins,
        });
        groups = loadGroups(myId());
        hub.conversations.joinAllKnown(); // ensureJoined registers keyHex before loading history
    }
    // Remove the group from this device with its history: the daemon topic doc is dropped too so the group does not re-surface. A `forgetDoc` failure is not thrown.
    async function removeGroupLocal(conv) {
        groups = removeGroup(myId(), conv.gid);
        if (conv?.topic) {
            try { await svc.forgetDoc(conv.topic); }
            catch (_) {
                toast?.({ message: tr('store.groupRemovedHistoryFailed'), variant: 'warn' });
            }
        }
    }

    async function sendDirect(peer, text) {
        const dm = await svc.topicFor(myId(), peer);
        await hub.conversations.ensureJoinedTopic(dm, [myId(), peer]);
        await svc.send(dm, text, null, peer); // dual-carry: the invite and key must arrive
    }
    async function sendToEach(peers, text) {
        const ok = await mapLimit(peers, 4, (m) => sendDirect(m, text).then(() => true, () => false));
        return ok.filter(Boolean).length;
    }

    // Group invite: a 1:1 message with the dchat:invite sentinel to each participant (dual-carry).
    // Includes keyHex so the recipient registers the same topic encryption key. Returns the number sent.
    async function inviteToGroup(group, targets = null) {
        if (!group || !myId()) return 0;
        const participants = Array.from(new Set([myId(), ...(group.members || [])]));
        // `keys` = full key history so new members can read old conversation; `keyHex` is still sent for old peers.
        const text = encodeInvite({
            topic: group.topic, title: group.title, members: participants,
            keyHex: group.keyHex, keys: groupKeys(group), admins: group.admins || [],
        });
        const to = (targets ?? participants).filter((m) => m !== myId());
        return sendToEach(to, text);
    }

    async function announce(group, sys) {
        const text = sysWireText(sys, (id) => hub.contacts.senderName(id));
        try {
            const res = await svc.sendSystem(group.topic, text, sys);
            const audience = [...new Set([...(group.members || []), ...(sys.type === 'remove' ? sys.members : [])])];
            hub.conversations.carryGroup(group.topic, audience, res, { text, sys }, { recheck: false });
        } catch (_) { /* the local member list is already right; the system message is only a notice */ }
    }

    // Add members to an existing group: invites to the new members, a system message to the group so older members' lists grow too.
    async function addMembers(group, ids) {
        if (!group?.topic || !myId() || !canManage(group, myId())) return { added: 0, sent: 0 };
        const fresh = [...new Set(ids)].filter((id) => id && id !== myId() && !(group.members || []).includes(id));
        if (!fresh.length) return { added: 0, sent: 0 };
        const updated = setMembers(myId(), group.topic, [...(group.members || []), ...fresh]);
        groups = loadGroups(myId());
        const sent = await inviteToGroup(updated, fresh);
        await announce(updated, { type: 'add', members: fresh });
        return { added: fresh.length, sent };
    }

    // Admin groups recompute from the whole log; older groups apply each message as it comes.
    function applyLog(topic, events, latest = null) {
        const g = groups.find((x) => x.topic === topic);
        if (!g) return;
        const folded = foldMembership(events, myId());
        if (folded) {
            const patch = { members: folded.members, admins: folded.admins, inactive: !folded.isMember };
            if (folded.title) patch.title = folded.title;
            if (folded.avatar !== undefined) patch.avatar = folded.avatar;
            patchGroup(myId(), topic, patch);
            groups = loadGroups(myId());
            rotateAfterLeave(topic, folded);
            return;
        }
        for (const e of latest ? [latest] : events) applyMembership(topic, e.sys, e.author);
    }

    // Only the longest-standing admin rotates, so two admins never race to the same epoch with different keys.
    const rotating = new Set();
    async function rotateAfterLeave(topic, folded) {
        const g = groups.find((x) => x.topic === topic);
        if (!g || !folded.isMember || folded.admins[0] !== myId() || rotating.has(topic)) return;
        const since = g.keyRotatedAt || 0;
        const left = folded.leaves.filter((l) => l.author !== myId() && l.ts > since);
        if (!left.length) return;
        rotating.add(topic);
        try { await rotateAndShare(g, left[left.length - 1].author); }
        finally { rotating.delete(topic); }
    }

    async function rotateAndShare(group, goneId = null) {
        const res = removeMemberAndRotate(myId(), group.topic, goneId);
        if (!res) return null;
        groups = loadGroups(myId());
        // Register the new key with the daemon before telling anyone, so replies are readable at once.
        try { await svc.setDocKey(group.topic, { keyHex: res.keyHex }); } catch (_) { /* registered again on ensureJoined */ }
        const text = encodeGroupKey({
            topic: group.topic, epoch: res.epoch, keyHex: res.keyHex, members: res.remaining,
        });
        const sent = await sendToEach(res.remaining.filter((m) => m !== myId()), text);
        return { rotated: true, sent, epoch: res.epoch };
    }

    /** Replace the group key without removing anyone. */
    async function rotateKey(group) {
        if (!group?.topic || group.inactive || !myId() || !canManage(group, myId()) || rotating.has(group.topic)) {
            return { rotated: false, sent: 0 };
        }
        rotating.add(group.topic);
        try { return (await rotateAndShare(group)) ?? { rotated: false, sent: 0 }; }
        finally { rotating.delete(group.topic); }
    }

    // Leaving is written under the current key so everyone can read it; the admin then rotates.
    async function leaveGroup(group) {
        if (!group?.topic || group.inactive || !myId()) return false;
        await announce(group, { type: 'leave', members: [] });
        patchGroup(myId(), group.topic, { inactive: true });
        groups = loadGroups(myId());
        return true;
    }

    async function renameGroup(group, title) {
        const clean = (title || '').trim().slice(0, TITLE_MAX);
        if (!group?.topic || group.inactive || !clean || clean === group.title) return false;
        patchGroup(myId(), group.topic, { title: clean });
        groups = loadGroups(myId());
        await announce(group, { type: 'rename', members: [], title: clean });
        return true;
    }

    async function setPhoto(group, image) {
        if (!group?.topic || group.inactive) return false;
        patchGroup(myId(), group.topic, { avatar: image });
        groups = loadGroups(myId());
        await announce(group, { type: 'avatar', members: [], image: image || null });
        return true;
    }

    async function setAdmin(group, memberId, on) {
        if (!group?.topic || !memberId || !isAdminMode(group) || !canManage(group, myId())) return false;
        const admins = on ? [...new Set([...group.admins, memberId])] : group.admins.filter((a) => a !== memberId);
        if (!admins.length) return false;
        patchGroup(myId(), group.topic, { admins });
        groups = loadGroups(myId());
        await announce(group, { type: on ? 'promote' : 'demote', members: [memberId] });
        return true;
    }

    // Group system message from another member: accepted only from a member of that group (or self).
    function applyMembership(topic, sys, fromPeer) {
        const g = groups.find((x) => x.topic === topic);
        if (!g || !sys) return false;
        if (fromPeer !== myId() && !(g.members || []).includes(fromPeer)) return false;
        if (sys.type === 'rename' || sys.type === 'avatar') {
            patchGroup(myId(), topic, sys.type === 'rename' ? { title: sys.title } : { avatar: sys.image });
            groups = loadGroups(myId());
            return true;
        }
        if (sys.type === 'leave') {
            if (fromPeer === myId()) patchGroup(myId(), topic, { inactive: true });
            else setMembers(myId(), topic, (g.members || []).filter((m) => m !== fromPeer));
            groups = loadGroups(myId());
            return true;
        }
        const next = applySys(g.members, sys, myId());
        const before = new Set(g.members || []);
        if (next.length === before.size && next.every((m) => before.has(m))) return false;
        setMembers(myId(), topic, next);
        groups = loadGroups(myId());
        return true;
    }

    /**
     * Remove a member: drop from the list, rotate the key, send the new key 1:1 to the remaining members.
     * The removed member only gets the `remove` system message, not the new key. The rotation holds even if some
     * sends fail; offline members read new messages once the key catches up via the mailbox.
     */
    async function removeMember(group, memberId) {
        if (!group?.topic || !memberId || !myId() || !canManage(group, myId())) return { rotated: false, sent: 0 };
        if (!(group.members || []).includes(memberId)) return { rotated: false, sent: 0 };
        if (isAdminMode(group)) patchGroup(myId(), group.topic, { admins: group.admins.filter((a) => a !== memberId) });
        // Written under the old key so the removed member can still read that they were removed.
        await announce(group, { type: 'remove', members: [memberId] });
        return (await rotateAndShare(group, memberId)) ?? { rotated: false, sent: 0 };
    }

    /** New group key (`dchat:groupkey:`) from a peer; rejected if the sender is not a member, or not an admin in an admin group. A lower epoch is rejected in `mergeGroupKey`. */
    async function acceptGroupKey(payload, fromPeer) {
        if (!payload?.topic || !fromPeer) return false;
        const g = groups.find((x) => x.topic === payload.topic);
        if (!g) return false;
        const members = new Set([...(g.members || []), myId()]);
        if (!members.has(fromPeer)) {
            toast?.(tr('store.foreignGroupKey'));
            return false;
        }
        if (!canManage(g, fromPeer)) {
            toast?.(tr('store.keyNotFromAdmin'));
            return false;
        }
        if (!mergeGroupKey(myId(), payload)) return false;
        groups = loadGroups(myId());

        const updated = groups.find((x) => x.topic === payload.topic);
        // Group without admins: members the sender removed are revoked too; the sender is authoritative over its rotation.
        if (!isAdminMode(updated) && Array.isArray(payload.members) && payload.members.length) {
            const remaining = new Set([...payload.members, fromPeer]);
            updated.members = (updated.members || []).filter((m) => m === myId() || remaining.has(m));
            saveGroups(myId(), groups);
        }
        for (const k of [...groupKeys(updated)].reverse()) {
            try { await svc.setDocKey(payload.topic, { keyHex: k.hex }); } catch (_) { /* registered again on ensureJoined */ }
        }
        return true;
    }

    return {
        get groups() { return groups; },
        boot, stop, syncWithNode, createGroup, acceptInvite, removeGroupLocal, inviteToGroup,
        removeMember, acceptGroupKey, addMembers, applyMembership, applyLog, setAdmin,
        leaveGroup, renameGroup, setPhoto, rotateKey,
    };
}
