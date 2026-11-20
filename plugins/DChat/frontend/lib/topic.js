// DChat domain topic derivation (pure functions). The daemon is topic-agnostic; this is domain logic one layer up, and MUST stay identical to legacy for `dchat` wire interop:
//   1:1  = sha256(sorted endpoint_id pair) hex
//   group = 32 random bytes (see groups.js genGroupTopic)
import { sha256Hex } from './crypto.js';

/** 1:1 topic = sha256(sorted(idA, idB)) hex; symmetric (argument order does not matter). */
export async function topicFor(a, b) {
    const pair = [a, b].sort().join(':');
    return sha256Hex(new TextEncoder().encode(pair));
}
