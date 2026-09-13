// Undangan grup lintas-perangkat sbg konvensi teks di atas pesan 1:1 — tanpa protokol daemon
// baru. Payload {topic,title,members,keyHex} (members = SEMUA peserta) di-base64 UTF-8-safe.
// keyHex = kunci enkripsi grup RAHASIA — aman dibawa di sini karena undangan dikirim sbg pesan
// 1:1 yang sudah terenkripsi ECDH di kernel. Sentinel `dchat:invite:` WAJIB identik legacy
// (interop wire `dchat`).

const PREFIX = 'dchat:invite:';
const HEX32 = /^[0-9a-f]{64}$/;

/** {topic,title,members,keyHex} → `dchat:invite:<base64>` (aman unicode). */
export function encodeInvite(payload) {
    return PREFIX + btoa(unescape(encodeURIComponent(JSON.stringify(payload))));
}

/** Teks pesan → undangan {topic,title,members,keyHex} atau null (bukan/rusak/topic invalid). */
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
                // Riwayat kunci (grup yang pernah dirotasi). Undangan dari peer versi lama
                // tak punya field ini — `[]`, dan `keyHex` di atas tetap jadi kuncinya.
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
