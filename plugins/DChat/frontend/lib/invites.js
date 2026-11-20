// A group invite = a text convention over a 1:1 message, no new daemon protocol. The payload
// {topic,title,members,keyHex,keys,admins} (members = all participants) is UTF-8-safe base64.
// keyHex is secret, and safe to carry here because 1:1 messages are already ECDH-encrypted in the kernel.
// The `dchat:invite:` sentinel must stay the same so other peers still recognise it.

const PREFIX = 'dchat:invite:';
const HEX32 = /^[0-9a-f]{64}$/;

/** {topic,title,members,keyHex} → `dchat:invite:<base64>` (unicode-safe). */
export function encodeInvite(payload) {
    return PREFIX + btoa(unescape(encodeURIComponent(JSON.stringify(payload))));
}

/** Message text → invite {topic,title,members,keyHex} or null (not one / corrupt / invalid topic). */
export function parseInvite(text) {
    if (typeof text !== 'string' || !text.startsWith(PREFIX)) return null;
    try {
        const json = decodeURIComponent(escape(atob(text.slice(PREFIX.length))));
        const p = JSON.parse(json);
        if (p && HEX32.test(p.topic || '') && Array.isArray(p.members)) {
            return {
                topic: p.topic,
                title: String(p.title || 'Grup'),
                members: p.members.filter((x) => HEX32.test(x)),
                keyHex: HEX32.test(p.keyHex || '') ? p.keyHex : null,
                admins: Array.isArray(p.admins) ? p.admins.filter((x) => HEX32.test(x)) : [],
                // Key history (groups that were rotated). An invite from an older peer has no such
                // field: `[]`, and the `keyHex` above stays the key.
                keys: Array.isArray(p.keys)
                    ? p.keys
                        .filter((k) => HEX32.test(k?.hex || '') && Number.isInteger(k?.epoch))
                        .map((k) => ({ hex: k.hex, epoch: k.epoch }))
                    : [],
            };
        }
    } catch (_) {}
    return null;
}
