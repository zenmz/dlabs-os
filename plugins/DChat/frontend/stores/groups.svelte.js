// Local group list + lifecycle (create/invite/accept/remove). A group is an FE construct (localStorage, random gossip topic); an invite is a 1:1 message with the dchat:invite sentinel carrying keyHex.

import {
    loadGroups, addGroup, removeGroup, upsertGroupByTopic, saveGroups,
    groupKeys, removeMemberAndRotate, mergeGroupKey,
} from '../lib/groups.js';
import { encodeInvite } from '../lib/invites.js';
import { encodeGroupKey } from '../lib/groupkeys.js';

import { tSync } from '@dlabsos/i18n';

const tr = (key, params) => tSync(key, params, 'dchat');

export function createGroupsStore({ svc, toast, hub }) {
    const myId = () => hub.identity.myId;
    let groups = $state([]);

    function boot() {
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
    }

    function createGroup({ title, members }) {
        const g = addGroup(myId(), { title, members, t: tr });
        groups = loadGroups(myId());
        hub.conversations.joinAllKnown();
        return g;
    }
    function acceptInvite(inv) {
        upsertGroupByTopic(myId(), {
            title: inv.title, members: inv.members.filter((x) => x !== myId()),
            topic: inv.topic, keyHex: inv.keyHex, keys: inv.keys, t: tr,
        });
        groups = loadGroups(myId());
        hub.conversations.joinAllKnown(); // ensureJoined registers keyHex before loading history
    }
    // Delete the group from THIS device with its history. As with contacts, removing only the group entry leaves the topic's doc alive in the daemon and can resurrect the "deleted" group. A `forgetDoc` failure is not thrown: the group entry is already gone and a half-cancelled state is worse than leftover history.
    async function removeGroupLocal(conv) {
        groups = removeGroup(myId(), conv.gid);
        if (conv?.topic) {
            try { await svc.forgetDoc(conv.topic); }
            catch (_) {
                toast?.({ message: tr('store.groupRemovedHistoryFailed'), variant: 'warn' });
            }
        }
    }

    // Group invite: a 1:1 dchat:invite sentinel message to every member (dual-carry), with keyHex so the receiver registers the same topic key. Returns the number sent.
    async function inviteToGroup(group) {
        if (!group || !myId()) return 0;
        const participants = Array.from(new Set([myId(), ...(group.members || [])]));
        // `keys` = the WHOLE key history so a new member can read pre-join conversation instead of seeing `dlenc1:` garbage; `keyHex` is still sent for old-version peers that do not understand `keys`.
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
                await svc.send(dm, text, null, m); sent++; // dual-carry: the invite must arrive too
            } catch (_) { /* one failure must not stop the rest */ }
        }
        return sent;
    }

    /*
     * Remove a member: drop from the list, rotate the key, then send the new key 1:1 to the REMAINING members. The removed member gets nothing: they keep the old key and history already on their device, but later messages use a key they lack.
     * If delivery to some members fails (offline) the rotation STILL applies; they see new messages as unreadable until the key follows via the mailbox. Chosen on purpose: the alternative delays cutting access because one peer is down.
     */
    async function removeMember(group, memberId) {
        if (!group?.topic || !memberId || !myId()) return { rotated: false, sent: 0 };
        const res = removeMemberAndRotate(myId(), group.topic, memberId);
        if (!res) return { rotated: false, sent: 0 };
        groups = loadGroups(myId());

        // Register the new key with the daemon BEFORE telling anyone: once the key spreads, replies can arrive at any time and this node must already read them.
        try { await svc.setDocKey(group.topic, { keyHex: res.keyHex }); } catch (_) { /* retried on ensureJoined */ }

        const text = encodeGroupKey({
            topic: group.topic, epoch: res.epoch, keyHex: res.keyHex, members: res.remaining,
        });
        let sent = 0;
        for (const m of res.remaining) {
            if (m === myId()) continue;
            try {
                const dm = await svc.topicFor(myId(), m);
                await hub.conversations.ensureJoinedTopic(dm, [myId(), m]);
                await svc.send(dm, text, null, m); sent++; // dual-carry: the key must arrive
            } catch (_) { /* one failure must not stop the rest */ }
        }
        return { rotated: true, sent, epoch: res.epoch };
    }

    /** New group key from a peer. REJECTED unless the sender is still a member of that group; otherwise any contact who knows the topic (e.g. a former member) could send `dchat:groupkey:` and force the whole group onto a key they control. A regressing epoch is rejected in `mergeGroupKey`. */
    async function acceptGroupKey(payload, fromPeer) {
        if (!payload?.topic || !fromPeer) return false;
        const g = groups.find((x) => x.topic === payload.topic);
        if (!g) return false;
        const anggota = new Set([...(g.members || []), myId()]);
        if (!anggota.has(fromPeer)) {
            toast?.(tr('store.foreignGroupKey'));
            return false;
        }
        if (!mergeGroupKey(myId(), payload)) return false;
        groups = loadGroups(myId());

        const updated = groups.find((x) => x.topic === payload.topic);
        // Members removed by the sender are removed here too so the member list does not diverge between nodes; the sender is authoritative over the rotation it performed.
        if (Array.isArray(payload.members) && payload.members.length) {
            const tersisa = new Set([...payload.members, fromPeer]);
            updated.members = (updated.members || []).filter((m) => m === myId() || tersisa.has(m));
            saveGroups(myId(), groups);
        }
        for (const k of [...groupKeys(updated)].reverse()) {
            try { await svc.setDocKey(payload.topic, { keyHex: k.hex }); } catch (_) { /* retried later */ }
        }
        return true;
    }

    return {
        get groups() { return groups; },
        boot, createGroup, acceptInvite, removeGroupLocal, inviteToGroup,
        removeMember, acceptGroupKey,
    };
}
