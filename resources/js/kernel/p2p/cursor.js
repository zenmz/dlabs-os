/**
 * cursor.js — helper GENERIK opsional buat plugin hitung "N item baru sejak terakhir
 * dilihat" di pipa `feed` (kernel P2P, daemons/p2p). Bukan bagian dari client.js:
 * plugin yang tak pernah import file ini sama sekali tak terpengaruh, kontrak
 * `p2p.feed()/doc()/mailbox()` tak berubah.
 *
 * Kenapa cuma `feed`: tiap event feed punya `seq` monoton (lihat client.js feed().
 * inventory/heads), jadi diff "N baru" presisi & murah. `doc()` cuma snapshot
 * key→value tanpa versi per-entry (tak bisa hitung presisi); `mailbox()` tak punya
 * endpoint riwayat/inbox (cuma live-listener + status outbox). Keduanya di luar
 * scope modul ini.
 *
 * Twin PHP (plugin server-side yang mau pola sama, mis. lewat Setting bukan
 * localStorage):
 *   $cursor = Setting::where('key', "p2p_cursor:{$plugin}:{$namespace}")->value('value');
 *   $lastSeq = $cursor['lastSeq'] ?? 0;
 *   Setting::updateOrCreate(
 *       ['key' => "p2p_cursor:{$plugin}:{$namespace}"],
 *       ['value' => ['lastSeq' => $seq, 'at' => now()->timestamp]],
 *   );
 */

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
 * @param {string} opts.plugin slug plugin pemanggil (mis. 'arisan') — namespacing localStorage.
 * @param {string} opts.namespace pembeda dalam plugin (mis. feed_id atau grup logis).
 * @param {object} opts.feedHandle handle hasil `ctx.p2p.feed(app)` milik plugin sendiri.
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
         * Read-only: bandingkan seq terkini feed dengan cursor tersimpan.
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

        /** Tandai sudah dilihat sampai `seq` (atau seq terkini kalau tak diberikan). */
        async markSeen(feed_id, seq) {
            const lastSeq = seq ?? (await currentSeq(feed_id));
            writeCursor(key, { lastSeq, at: Date.now() });
        },

        /** Cursor tersimpan mentah, tanpa fetch ke daemon. */
        peek() {
            return readCursor(key);
        },

        /** Hapus cursor tersimpan (mis. saat plugin di-uninstall/reset). */
        clear() {
            removeCursor(key);
        },
    };
}
