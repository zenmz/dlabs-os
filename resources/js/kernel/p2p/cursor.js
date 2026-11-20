/** Optional generic helper for plugins to count "N new items since last seen" on a P2P `feed` (uses the monotonic `seq` of feed events). */

const inMemoryFallback = new Map();

function storageKey(plugin, namespace) {
    return `p2p.cursor.v1:${plugin}:${namespace}`;
}

function readCursor(key) {
    try {
        const raw = localStorage.getItem(key);
        return raw ? JSON.parse(raw) : null;
    } catch {
        return inMemoryFallback.get(key) ?? null;
    }
}

function writeCursor(key, value) {
    try {
        localStorage.setItem(key, JSON.stringify(value));
    } catch {
        inMemoryFallback.set(key, value);
    }
}

function removeCursor(key) {
    try {
        localStorage.removeItem(key);
    } catch {
        inMemoryFallback.delete(key);
    }
}

function maxSeq(events) {
    return events.reduce((max, e) => Math.max(max, e.seq ?? 0), 0);
}

/**
 * @param {object} opts
 * @param {string} opts.plugin calling plugin slug (e.g. 'arisan') — localStorage namespacing.
 * @param {string} opts.namespace discriminator within the plugin (e.g. feed_id or a logical group).
 * @param {object} opts.feedHandle handle from the plugin's own `ctx.p2p.feed(app)`.
 * @returns handle { check, markSeen, peek, clear }
 */
export function feedCursor({ plugin, namespace, feedHandle }) {
    const key = storageKey(plugin, namespace);

    async function currentSeq(feed_id) {
        const events = await feedHandle.inventory(feed_id);
        return maxSeq(Array.isArray(events) ? events : []);
    }

    return {
        /**
         * Read-only: compares the feed's current seq with the stored cursor.
         * @returns {Promise<{newCount:number, lastSeq:number, currentSeq:number, isFirstView:boolean}>}
         */
        async check(feed_id) {
            const stored = readCursor(key);
            const isFirstView = stored == null;
            const lastSeq = stored?.lastSeq ?? 0;
            const seq = await currentSeq(feed_id);
            return {
                newCount: Math.max(0, seq - lastSeq),
                lastSeq,
                currentSeq: seq,
                isFirstView,
            };
        },

        /** Marks as seen up to `seq` (or the current seq if omitted). */
        async markSeen(feed_id, seq) {
            const lastSeq = seq ?? (await currentSeq(feed_id));
            writeCursor(key, { lastSeq, at: Date.now() });
        },

        /** Raw stored cursor, without fetching from the daemon. */
        peek() {
            return readCursor(key);
        },

        /** Clears the stored cursor (e.g. when the plugin is uninstalled/reset). */
        clear() {
            removeCursor(key);
        },
    };
}
