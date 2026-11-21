import { writable } from 'svelte/store';
import { createMeshApi } from './meshApi.js';

const POLL_MS = 30000;

/**
 * Counts what waits for the owner (peer action requests + assistant proposals) and calls `onNew` for items not seen
 * before. `enabled` turns false when the widget's confirmation route answers 404 (agent mesh off).
 */
export function watchPending(apiBase, onNew) {
    const api = createMeshApi(apiBase);
    const state = writable({ enabled: false, count: 0 });
    const seen = new Set();
    let first = true;
    let timer = null;
    let inFlight = false;
    let stopped = false;

    async function poll() {
        if (stopped || inFlight || (typeof document !== 'undefined' && document.visibilityState !== 'visible' && !first)) return;
        inFlight = true;
        try {
            await pollOnce();
        } finally {
            inFlight = false;
        }
    }

    async function pollOnce() {
        let proposals;
        try {
            proposals = await api.proposals();
        } catch (e) {
            state.set({ enabled: e.status !== 404 && !first, count: 0 });
            if (e.status === 404) stop();
            return;
        }
        let queue;
        try {
            queue = await api.queue();
        } catch {
            // without the queue the waiting set is unknown; keep what was seen so nothing is announced twice
            return;
        }
        if (stopped) return;
        const keys = [...proposals.map((p) => `p:${p.id}`), ...queue.map((q) => `q:${q.sender}:${q.corr_id}`)];
        const fresh = keys.filter((k) => !seen.has(k));
        // keep only what is still waiting, so the set does not grow for the life of the panel
        seen.clear();
        keys.forEach((k) => seen.add(k));
        if (!first && fresh.length) onNew(fresh.length);
        first = false;
        state.set({ enabled: true, count: keys.length });
    }

    function stop() {
        stopped = true;
        clearInterval(timer);
        timer = null;
    }

    poll();
    timer = setInterval(poll, POLL_MS);

    return { subscribe: state.subscribe, refresh: poll, stop };
}
