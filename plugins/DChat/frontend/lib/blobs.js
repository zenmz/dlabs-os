// File blob byte state machine: which are pulled, which failed, when a re-pull is allowed. File/photo/voice bytes do NOT travel with the message; it carries only `file.id` (sha256) and the bytes are pulled from the SENDER's daemon via `svc.pullFile`. So bytes only arrive while the sender is online and 'missing' is a normal state (peer offline), not an error.
// The state map is REPLACED (new object), not mutated: its owner is a `$state` read by legacy-mode components (MessageBubble), and adding a key to the same object does not trigger a render. A pure module without runes so it is testable with `node --test`.

/**
 * @param {object} deps
 * @param {{ pullFile:(peer:string,id:string)=>Promise<any>, fileUrl:(id:string)=>string }} deps.svc
 * @param {() => Record<string, undefined|'pending'|'ready'|'missing'>} deps.getState blob id → status map
 * @param {(next:Record<string,string|undefined>) => void} deps.setState install the NEW map
 * @param {() => Iterable<Array<object>>} deps.messages message lists (per topic)
 */
export function createBlobTracker({ svc, getState, setState, messages }) {
    const statusOf = (id) => getState()[id];
    const mark = (id, status) => setState({ ...getState(), [id]: status });

    /** URL for <img>/<video>/<audio>; '' = do not render media (bytes missing). */
    function mediaSrc(f) {
        if (f?.localUrl) return f.localUrl;
        if (!f?.id) return '';
        const st = statusOf(f.id);
        if (st === 'missing') return '';
        const url = svc.fileUrl(f.id);
        // Cache-bust ONLY when new bytes land; the previous src was cached as a 404.
        return st === 'ready' ? `${url}?v=r` : url;
    }

    function blobStatus(f) { return f?.id ? statusOf(f.id) : undefined; }

    /** Pull bytes once per id; 'pending'/'ready' = leave alone. */
    async function ensureBlob(m) {
        const f = m?.file;
        if (!f?.id || f.localUrl) return;
        const id = f.id;
        const st = statusOf(id);
        if (st === 'ready' || st === 'pending') return;
        mark(id, 'pending');
        try {
            const res = await svc.pullFile(m.author, id);
            mark(id, res?.ok ? 'ready' : 'missing');
        } catch (_) {
            mark(id, 'missing');
        }
    }

    /** "Retry" button: open the gate then pull. */
    function retryBlob(m) { if (m?.file?.id) { mark(m.file.id, undefined); ensureBlob(m); } }

    /** Daemon 'file' event: bytes landed without us asking. */
    function markReady(id) { if (id) mark(id, 'ready'); }

    /** Peer back online → re-pull bytes that failed earlier, only files SENT by that peer: pulls always target the author, so other online peers do not help. With custody (kernel `custody.rs`) the author is no longer the only source; a custodian can PUSH the bytes any time, arriving via the 'file' event → `markReady`, not via this function. */
    function retryMissingBlobsFrom(peer) {
        for (const list of messages()) {
            for (const m of list) {
                if (m.author !== peer || !m.file?.id || m.file.localUrl) continue;
                if (statusOf(m.file.id) !== 'missing') continue;
                mark(m.file.id, undefined); // open the ensureBlob gate (skips 'ready'/'pending')
                ensureBlob(m);
            }
        }
    }

    return { mediaSrc, blobStatus, ensureBlob, retryBlob, markReady, retryMissingBlobsFrom };
}
