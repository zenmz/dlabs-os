// Rotasi kunci grup sbg konvensi teks di atas pesan 1:1 — tanpa protokol daemon baru, pola
// persis `lib/invites.js`. Payload {topic, epoch, keyHex, members} di-base64 UTF-8-safe.
//
// keyHex di sini RAHASIA dan aman dibawa begini karena pesan 1:1-nya sendiri sudah terenkripsi
// ECDH di kernel. Yang TIDAK dijamin oleh format ini: siapa pengirimnya. Karena itu penerima
// WAJIB memverifikasi bahwa pengirim masih anggota grup yang bersangkutan sebelum menerima
// kunci (lihat `stores/groups.svelte.js` → `acceptGroupKey`) — tanpa itu, kontak mana pun bisa
// mengirim `dchat:groupkey:` dan mengambil alih grup orang lain.
//
// Sentinel-nya sengaja BEDA dari `dchat:invite:`: peer versi lama yang belum paham rotasi akan
// melihatnya sebagai teks tak dikenal dan mengabaikannya, bukan salah menafsirkannya sebagai
// undangan yang menimpa grup.

const PREFIX = 'dchat:groupkey:';
const HEX32 = /^[0-9a-f]{64}$/;

/** {topic, epoch, keyHex, members} → `dchat:groupkey:<base64>` (aman unicode). */
export function encodeGroupKey(payload) {
    return PREFIX + btoa(unescape(encodeURIComponent(JSON.stringify(payload))));
}

/**
 * Teks pesan → {topic, epoch, keyHex, members} atau null (bukan/rusak/tak masuk akal).
 * Fail-closed seperti `parseInvite`: apa pun yang meragukan jadi `null`, karena yang di
 * ujung sana adalah kunci enkripsi — menebak-nebak di sini berarti menerima kunci sampah dan
 * membuat percakapan tak terbaca.
 */
export function parseGroupKey(text) {
    if (typeof text !== 'string' || !text.startsWith(PREFIX)) return null;
    try {
        const json = decodeURIComponent(escape(atob(text.slice(PREFIX.length))));
        const p = JSON.parse(json);
        if (!p || !HEX32.test(p.topic || '') || !HEX32.test(p.keyHex || '')) return null;
        // Epoch wajib bilangan bulat positif: 0 itu epoch grup awal (dari undangan), jadi
        // "rotasi ke epoch 0" tak punya arti dan cuma bisa datang dari payload rusak.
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
