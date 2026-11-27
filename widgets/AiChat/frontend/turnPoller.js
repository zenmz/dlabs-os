// Follows an owner turn that aichatd runs after the send request returned; one poll per turn, shared by every panel that waits on it.

const following = new Map();

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Resolves with the closed turn (`status` done or failed), or `{status: 'lost'}` when the server no longer knows it or it never ends. */
export function followTurn(apiBase, sessionId, turnId, { interval = 1000, maxMs = 20 * 60 * 1000, fetchFn = (...a) => fetch(...a) } = {}) {
    if (following.has(turnId)) return following.get(turnId);
    const done = (async () => {
        const until = Date.now() + maxMs;
        while (Date.now() < until) {
            await sleep(interval);
            try {
                const res = await fetchFn(`${apiBase}/${encodeURIComponent(sessionId)}/turns/${encodeURIComponent(turnId)}`, { headers: { Accept: 'application/json' } });
                if (res.status === 404) return { status: 'lost' };
                const data = await res.json().catch(() => null);
                if (res.ok && data && data.status !== 'running') return data;
            } catch {
                // a busy or restarting server: keep asking until the deadline
            }
        }
        return { status: 'lost' };
    })().finally(() => following.delete(turnId));
    following.set(turnId, done);
    return done;
}
