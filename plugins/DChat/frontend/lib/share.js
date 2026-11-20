// `ctx.args.share = {kind, ref, nonce}`: another package asks DChat to send one card (see plugins/DChat/30-cards.md, "Sharing").
import { isCardKind, isCardRef } from './card.js';

const NONCE = /^[0-9a-f]{16,64}$/i;
const LEDGER_KEY = 'dchatv2.shared';
const LEDGER_MAX = 200;

/** {kind, ref, nonce} or null when the request is malformed. */
export function parseShare(share) {
    if (!share || typeof share !== 'object') return null;
    const { kind, ref, nonce } = share;
    if (!isCardKind(kind) || !isCardRef(ref) || typeof nonce !== 'string' || !NONCE.test(nonce)) return null;
    return { kind, ref, nonce: nonce.toLowerCase() };
}

// Sent nonces outlive the window: its args persist, so a reload before it closes must not send the card again.
export function createShareLedger(storage = globalThis.localStorage) {
    function read() {
        try {
            const list = JSON.parse(storage?.getItem(LEDGER_KEY) ?? '[]');
            return Array.isArray(list) ? list : [];
        } catch (_) {
            return [];
        }
    }

    return {
        has(nonce) {
            return read().includes(nonce);
        },
        record(nonce) {
            const list = read().filter((n) => n !== nonce);
            list.push(nonce);
            try {
                storage?.setItem(LEDGER_KEY, JSON.stringify(list.slice(-LEDGER_MAX)));
            } catch (_) {}
        },
    };
}
