// topic.js — derivasi topic domain DChat (fungsi murni). Daemon topic-agnostic; ini
// domain logic lapisan atas. WAJIB identik dgn legacy agar interop wire `dchat`:
//   1:1  = sha256(pasangan endpoint_id terurut) hex
//   grup = 32-byte acak (lihat groups.js genGroupTopic)
import { sha256Hex } from './crypto.js';

/** Topic 1:1 = sha256(sorted(idA, idB)) hex. Simetris (urutan argumen tak berpengaruh). */
export async function topicFor(a, b) {
    const pair = [a, b].sort().join(':');
    return sha256Hex(new TextEncoder().encode(pair));
}
