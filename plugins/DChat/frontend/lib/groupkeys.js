// Group key rotation as a text convention over 1:1 messages (no new daemon protocol), same pattern as `lib/invites.js`. Payload {topic, epoch, keyHex, members} is UTF-8-safe base64.
// keyHex is SECRET and safe to carry here because the 1:1 message itself is ECDH-encrypted in the kernel. The format does NOT guarantee who sent it, so the receiver MUST verify the sender is still a member of that group before accepting the key (see `stores/groups.svelte.js` → `acceptGroupKey`); otherwise any contact could send `dchat:groupkey:` and take over someone else's group.
// The sentinel deliberately DIFFERS from `dchat:invite:`: old-version peers that do not know rotation see unknown text and ignore it instead of misreading it as an invite that overwrites the group.

const PREFIX = 'dchat:groupkey:';
const HEX32 = /^[0-9a-f]{64}$/;

/** {topic, epoch, keyHex, members} → `dchat:groupkey:<base64>` (unicode-safe). */
export function encodeGroupKey(payload) {
    return PREFIX + btoa(unescape(encodeURIComponent(JSON.stringify(payload))));
}

/** Message text → {topic, epoch, keyHex, members} or null (not one / corrupt / implausible). Fail-closed like `parseInvite`: anything doubtful becomes `null`, because guessing here would accept a garbage encryption key and make the conversation unreadable. */
export function parseGroupKey(text) {
    if (typeof text !== 'string' || !text.startsWith(PREFIX)) return null;
    try {
        const json = decodeURIComponent(escape(atob(text.slice(PREFIX.length))));
        const p = JSON.parse(json);
        if (!p || !HEX32.test(p.topic || '') || !HEX32.test(p.keyHex || '')) return null;
        // Epoch must be a positive integer: 0 is the initial group epoch (from the invite), so "rotate to epoch 0" is meaningless and can only come from a corrupt payload.
        if (!Number.isInteger(p.epoch) || p.epoch < 1) return null;
        return {
            topic: p.topic,
            epoch: p.epoch,
            keyHex: p.keyHex,
            members: Array.isArray(p.members) ? p.members.filter((x) => HEX32.test(x)) : [],
        };
    } catch (_) {}
    return null;
}
