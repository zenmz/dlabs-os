// SDK P2P bersama (ctx.p2p) — kapabilitas core communication bawaan kernel, dipakai
// plugin/widget apa pun (DChat dst) tanpa import internal. Singleton level-modul: satu
// koneksi SSE ke daemon p2pd dibagi semua konsumen (pola metricsStore).
//
// KERNEL BUTA-DOMAIN: SDK ini TAK punya semantik chat/pesan lagi — cuma empat pipa
// generik di atas transport iroh: `doc()` (CRDT LWW opaque), `topic()` (pubsub ephemeral),
// `feed()` (append-only log), `mailbox()` (kurir 1:1 opaque). Semantik "pesan/edit/reaksi"
// pindah ke plugin (DChat membangun ulang chat di atas `doc()`). Lihat
// docs/10-planning/30-p2p-mesh-fabric.md.
//
// Realtime = browser ⇄ daemon lokal langsung (SSE + POST). Laravel (/api/p2p/*) hanya
// control-plane: kontak, config relay/presence, & ICE.
//
// Degrade halus: kalau daemon mati, status.online=false, on()/subscribe tetap aman,
// operasi tulis menolak lembut (melempar; konsumen tangkap) — konsumen tampilkan
// "P2P tak tersedia".

import { writable } from 'svelte/store';
import { safeCall, warn } from '../lib/log.js';

const RECONNECT_DELAY = 5000;
const LARAVEL = '/api/p2p'; // control-plane (kontak, config, ICE)

// Status koneksi daemon (store subscribe-able untuk indikator UI).
export const p2pStatus = writable({ online: false, endpointId: null });

// Status koneksi iroh NYATA per-peer (union lintas topic) — beda dari p2pStatus
// (liveness daemon lokal). Sumber: event 'presence' (GossipEvt::NeighborUp/Down asli,
// fabric.rs presence_up/down) + snapshot awal GET /presence/online tiap SSE
// connect/reconnect (fetchOnlineSnapshot). Reusable lintas plugin — DChat cs tak perlu
// lagi bookkeeping Set sendiri.
export const connectedPeers = writable(new Set());

// Status koneksi keep-alive kontak "auto-connect" (pin) — endpoint_id → {connected, path,
// last_ok}. Sumber: event 'pin_status' (transisi, tasks.rs spawn_pin_keepalive) + snapshot
// GET /pins/status tiap SSE connect. Beda dari connectedPeers (gossip-neighbor lintas topic):
// ini koneksi iroh yang SENGAJA ditahan hidup ke pin. Dipakai UI status auto-connect (WS-C).
export const pinnedLinks = writable(new Map());

let daemonBase = 'http://127.0.0.1:3040'; // ditimpa dari /api/p2p/info kalau ada
let iceServers = [];
let es = null;
let reconnectTimer = null;
let initPromise = null;

// listener event: type ('change'|'topic'|'feed'|'mailbox'|'presence'|'*') → Set<callback>
const listeners = new Map();

function dispatch(evt) {
    const type = evt?.type || '*';
    for (const cb of listeners.get(type) || []) safeCall('p2p', cb, evt);
    for (const cb of listeners.get('*') || []) safeCall('p2p', cb, evt);
}

// Bookkeeping internal connectedPeers — didaftarkan langsung ke `listeners` (bukan
// lewat p2p.on(), yang butuh ensureInit()) supaya aktif sebelum konsumen mana pun
// sempat panggil apa pun; aman karena dispatch() baru jalan setelah SSE benar-benar
// terbuka (openStream(), dipicu ensureInit() saat konsumen pertama pakai SDK).
function onPresenceEvt(evt) {
    connectedPeers.update((set) => {
        const next = new Set(set);
        if (evt.online) next.add(evt.peer); else next.delete(evt.peer);
        return next;
    });
}
function onPresenceSnapshotEvt(evt) {
    connectedPeers.set(new Set(evt.peers));
}
listeners.set('presence', new Set([onPresenceEvt]));
listeners.set('presence_snapshot', new Set([onPresenceSnapshotEvt]));

function onPinStatusEvt(evt) {
    pinnedLinks.update((m) => {
        const next = new Map(m);
        next.set(evt.peer, { connected: !!evt.connected, path: evt.path, last_ok: evt.last_ok });
        return next;
    });
}
listeners.set('pin_status', new Set([onPinStatusEvt]));

// Daemon bilang stream KITA tertinggal dan sejumlah event dibuang. Koneksinya masih hidup,
// jadi onopen tak akan jalan lagi — padahal justru presence & pin_status yang paling menderita:
// keduanya transisi, dan satu transisi yang hilang membuat status nyangkut sampai reconnect
// berikutnya (bisa berjam-jam). Yang dilakukan sama persis dengan onopen: tarik ulang
// snapshot-nya, tak ada kode baru selain pemicunya.
function onLaggedEvt(evt) {
    warn('p2p', `stream tertinggal — ${evt?.dropped ?? '?'} event dibuang daemon, menarik ulang snapshot`);
    fetchOnlineSnapshot();
    fetchPinStatusSnapshot();
}
listeners.set('lagged', new Set([onLaggedEvt]));

// --- helper base64 (payload pubsub/feed dikirim/diterima sbg string base64) ---
function b64encodeBytes(bytes) {
    let bin = '';
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    return btoa(bin);
}
function b64decodeBytes(str) {
    const bin = atob(str);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return bytes;
}
/** Encode input jadi base64 string. Uint8Array → apa adanya; string → utf8; lainnya → JSON. */
function toB64(input) {
    if (input instanceof Uint8Array) return b64encodeBytes(input);
    if (typeof input === 'string') return b64encodeBytes(new TextEncoder().encode(input));
    return b64encodeBytes(new TextEncoder().encode(JSON.stringify(input)));
}
/** Decode base64 → objek JSON (null kalau bukan JSON valid). */
function b64ToJson(str) {
    try { return JSON.parse(new TextDecoder().decode(b64decodeBytes(str))); } catch (_) { return null; }
}

async function loadInfo() {
    try {
        const r = await fetch(`${LARAVEL}/info`, { credentials: 'same-origin' });
        if (r.ok) {
            const info = await r.json();
            if (info?.daemon_base) daemonBase = info.daemon_base.replace(/\/$/, '');
            iceServers = Array.isArray(info?.ice) ? info.ice : [];
        }
    } catch (e) { warn('p2p', 'gagal memuat /info — daemon_base & ICE servers pakai fallback', e); }
}

async function loadIdentity() {
    try {
        const r = await fetch(`${daemonBase}/identity`);
        if (r.ok) {
            const id = (await r.json())?.endpoint_id ?? null;
            p2pStatus.update((s) => ({ ...s, endpointId: id }));
            return id;
        }
    } catch (e) { warn('p2p', 'gagal memuat identity (daemon mati?)', e); }
    return null;
}

// Snapshot `online_peers` daemon (union refcount lintas topic) — dipanggil tiap SSE
// connect/reconnect supaya status online/offline TAK nyangkut kalau transisi
// NeighborUp/Down sudah terjadi sebelum browser sempat dengar (SSE tak replay event lama).
async function fetchOnlineSnapshot() {
    try {
        const r = await fetch(`${daemonBase}/presence/online`);
        const data = await r.json().catch(() => ({}));
        if (r.ok && Array.isArray(data.peers)) dispatch({ type: 'presence_snapshot', peers: data.peers });
    }
    catch (e) { warn('p2p', 'gagal memuat presence/online — event NeighborUp berikutnya tetap jalan', e); }
}

// Snapshot status keep-alive pin tiap SSE connect/reconnect (event pin_status tak di-replay).
async function fetchPinStatusSnapshot() {
    try {
        const r = await fetch(`${daemonBase}/pins/status`);
        const data = await r.json().catch(() => ({}));
        if (r.ok && Array.isArray(data.links)) {
            const m = new Map();
            for (const l of data.links) m.set(l.peer, { connected: !!l.connected, path: l.path, last_ok: l.last_ok });
            pinnedLinks.set(m);
        }
    } catch (e) { warn('p2p', 'gagal memuat pins/status — event pin_status berikutnya tetap jalan', e); }
}

function openStream() {
    if (es) { es.close(); es = null; }
    const src = new EventSource(`${daemonBase}/events`);
    es = src;
    src.onopen = () => {
        p2pStatus.update((s) => ({ ...s, online: true }));
        fetchOnlineSnapshot();
        fetchPinStatusSnapshot();
    };
    src.onmessage = (e) => {
        // Menelan bukan cuma JSON rusak: dispatch() memanggil tiap listener lewat
        // safeCall (sudah di-log sendiri), tapi exception yang lolos SAMPAI SINI
        // berarti bug di dispatch() sendiri (mis. tipe evt tak dikenal) — jangan
        // sampai hilang tanpa jejak.
        try { dispatch(JSON.parse(e.data)); } catch (err) { warn('p2p', 'gagal memproses pesan SSE', err); }
    };
    src.onerror = () => {
        p2pStatus.update((s) => ({ ...s, online: false }));
        src.close();
        es = null;
        clearTimeout(reconnectTimer);
        reconnectTimer = setTimeout(openStream, RECONNECT_DELAY);
    };
}

/** Inisialisasi lazy (idempoten): muat info+identitas lalu buka SSE. */
function ensureInit() {
    if (initPromise) return initPromise;
    initPromise = (async () => {
        await loadInfo();
        await loadIdentity();
        openStream();
    })();
    return initPromise;
}

async function daemonPost(path, body) {
    await ensureInit();
    const r = await fetch(`${daemonBase}${path}`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(body),
    });
    if (!r.ok) throw new Error(`p2pd ${path} → ${r.status}`);
    return r.json().catch(() => ({}));
}

async function daemonGet(path) {
    await ensureInit();
    const r = await fetch(`${daemonBase}${path}`);
    if (!r.ok) throw new Error(`p2pd ${path} → ${r.status}`);
    return r.json().catch(() => ({}));
}

async function laravel(path, opts = {}) {
    const r = await fetch(`${LARAVEL}${path}`, { credentials: 'same-origin', ...opts });
    if (!r.ok) throw new Error(`p2p api ${path} → ${r.status}`);
    return r.json().catch(() => ({}));
}

export const p2p = {
    status: p2pStatus,
    connectedPeers, // Set<endpoint_id> reaktif — status koneksi iroh nyata, lintas topic
    pinnedLinks,    // Map<endpoint_id, {connected,path,last_ok}> reaktif — status auto-connect (pin)

    /** Pastikan terhubung; resolve {endpointId, ice}. Aman dipanggil berkali-kali. */
    async ready() {
        await ensureInit();
        let endpointId = null;
        p2pStatus.subscribe((s) => (endpointId = s.endpointId))();
        return { endpointId, ice: iceServers };
    },

    /** Endpoint id (identitas DLabsOS) — null kalau daemon belum siap. */
    async identity() {
        await ensureInit();
        return loadIdentity();
    },

    iceServers() { return iceServers; },

    /**
     * Langganan event mentah daemon (buta-domain). type:
     * - 'change'   {topic,key,value}   — dokumen CRDT-LWW; value=null ⇒ key dihapus.
     *              Lebih enak via `doc(topic).subscribe()`.
     * - 'topic'    {topic,payload}     — pubsub ephemeral; payload base64 (bytes).
     *              Lebih enak via `topic(id).on()`.
     * - 'feed'     {app,feed_id,event_id,refs,seq,sender,payload} — append-only log;
     *              payload base64 dari JSON. Lebih enak via `feed(app).on()`.
     * - 'feed_fork'{feed_id,seq,a,b} · 'feed_full'{feed_id} — anomali/kompaksi feed.
     * - 'mailbox'  {app,msg_type,id,payload} — kurir 1:1 opaque; payload string.
     *              Lebih enak via `mailbox(app).on()`.
     * - 'delivered'{topic}             — konfirmasi kirim mailbox (topic `mailbox:{app}:{id}`).
     * - 'presence' {topic,peer,online} · 'presence_snapshot' {peers} — lebih enak via
     *              store `p2p.connectedPeers` (Set<endpoint_id> reaktif, sudah mirror
     *              kedua event ini, lintas topic).
     * - 'signal'   {from,data}         — relay WebRTC.
     * - 'file'     {id,name,mime,size,from} · 'file-progress' {...}
     * - '*'        — semua event.
     * @returns unsubscribe()
     */
    on(type, cb) {
        ensureInit();
        if (!listeners.has(type)) listeners.set(type, new Set());
        listeners.get(type).add(cb);
        return () => listeners.get(type)?.delete(cb);
    },

    /**
     * Dokumen CRDT-LWW **opaque** — pipa shared-state generik (chat, task board, handover).
     * Daemon perlakukan value sbg string opaque; plugin JSON.stringify/parse sendiri.
     * Persist + disync antar-peer (catch-up saat peer online). Concurrency field-level:
     * pakai sub-key (mis. `task:1:status` vs `task:1:assignee`).
     * @param {string} topic id topic (dihitung lapisan atas, mis. sha256 pasangan id).
     * @returns handle { join, put, del, get, entries, subscribe }
     */
    doc(topic) {
        return {
            /** Subscribe/buat topic doc. members = daftar endpoint_id anggota. */
            join: (members = []) => daemonPost('/docs', { topic, members }),
            /**
             * Daftarkan kunci enkripsi topik (WS-E-P1) — value doc terenkripsi di kabel.
             * 1:1: {peer} → daemon derive ECDH dari enc_pubkey peer. Grup: {keyHex} → kunci
             * simetris acak (didistribusi via mailbox). Panggil SEBELUM baca/tulis pesan.
             */
            setKey: ({ peer, keyHex } = {}) =>
                daemonPost('/docs/key', { topic, peer, key_hex: keyHex }),
            /** Set nilai key. value dikirim sbg STRING (JSON.stringify kalau bukan string). */
            put: (key, value) =>
                daemonPost('/docs/put', {
                    topic,
                    key,
                    value: typeof value === 'string' ? value : JSON.stringify(value),
                }),
            /** Hapus key. */
            del: (key) => daemonPost('/docs/delete', { topic, key }),
            /**
             * Set banyak key sekaligus — SATU simpan + SATU broadcast di daemon.
             * `entries` = [{key, value}]; value dikirim sbg STRING seperti `put`.
             * Wire doc itu snapshot PENUH per tulis, jadi N panggilan `put` = N serialisasi
             * dokumen yang tiap kali makin besar (kuadratik terhadap N). Pakai ini untuk
             * penulisan berkelompok.
             */
            putMany: (entries) =>
                daemonPost('/docs/put_many', {
                    topic,
                    entries: (entries || []).map(({ key, value }) => ({
                        key,
                        value: typeof value === 'string' ? value : JSON.stringify(value),
                    })),
                }),
            /**
             * Lupakan SELURUH doc topic ini di node ini — hapus berkasnya, cabut langganan
             * gossipnya. LOKAL: peer lain tetap memegang salinannya, dan pesan BARU dari
             * mereka akan membangun docnya kembali (itu perilaku benar, bukan regresi).
             * Byte blob TIDAK ikut terhapus (beralamat-isi, bisa dirujuk percakapan lain).
             */
            forget: () => daemonPost('/docs/forget', { topic }),
            /** Semua entri sbg objek {key: value} (tiap value di-JSON.parse; fallback raw string). */
            entries: async () => {
                const data = await daemonGet(`/docs/entries?topic=${encodeURIComponent(topic)}`);
                const map = data?.entries ?? {};
                const out = {};
                for (const [k, v] of Object.entries(map)) {
                    try { out[k] = JSON.parse(v); } catch (_) { out[k] = v; }
                }
                return out;
            },
            /** Ambil satu value (undefined kalau tak ada). */
            get: async (key) => (await p2p.doc(topic).entries())[key],
            /**
             * Langgan perubahan dokumen INI (filter by topic). cb({key, value}) — value
             * sudah di-JSON.parse; value=null ⇒ key dihapus. @returns unsubscribe().
             */
            subscribe: (cb) =>
                p2p.on('change', (e) => {
                    if (e.topic !== topic) return;
                    if (e.value == null) { safe(cb, { key: e.key, value: null }); return; }
                    let value = e.value;
                    try { value = JSON.parse(e.value); } catch (_) { /* biarkan mentah */ }
                    safe(cb, { key: e.key, value });
                }),
        };
    },

    /**
     * Enumerasi topic doc yang punya entri (buta-domain — daemon cuma scan file `.automerge`
     * + hitung key, tak mendekripsi value). Dipakai lapisan atas utk men-surface topic yang
     * pesannya di-fold saat app tertutup tapi belum pernah di-join. @returns [{topic, count}].
     */
    listDocs: async () => {
        const data = await daemonGet('/docs');
        return Array.isArray(data?.docs) ? data.docs : [];
    },

    /**
     * Pubsub ephemeral (gossip fire-and-forget) — TAK persist, TAK sync catch-up. Cocok
     * utk sinyal realtime murah (typing indicator, presence granular, cursor live). Payload
     * opaque bytes; helper encode/decode base64 di dalam.
     * @param {string} id id topic pubsub.
     * @returns handle { subscribe, publish, on }
     */
    topic(id) {
        return {
            /** Subscribe topic. mode 'ephemeral' (default). members = anggota (mode terkelola). */
            subscribe: (mode = 'ephemeral', members = []) =>
                daemonPost('/topics/subscribe', { topic: id, mode, members }),
            /** Publish. payload Uint8Array/string/objek → di-base64-encode (objek via JSON). */
            publish: (payload) => daemonPost('/topics/publish', { topic: id, payload: toB64(payload) }),
            /** Langgan pesan masuk topic INI. cb(bytes:Uint8Array). @returns unsubscribe(). */
            on: (cb) =>
                p2p.on('topic', (e) => {
                    if (e.topic !== id) return;
                    safe(cb, b64decodeBytes(e.payload));
                }),
        };
    },

    /**
     * Feed append-only (log ber-hash, causal refs) — pipa event-sourcing generik (audit
     * trail, activity stream, ledger opaque). Setiap append dapat {event_id, seq}; daemon
     * deteksi fork (dua head bersaing) via event `feed_fork`.
     * @param {string} app label pendek unik plugin (routing, opaque bagi daemon).
     * @returns handle { subscribe, append, inventory, get, heads, status, on, onFork }
     */
    feed(app) {
        return {
            /** Subscribe/buat feed. members = daftar endpoint_id anggota. */
            subscribe: (feed_id, members = []) => daemonPost('/feed/subscribe', { feed_id, members }),
            /**
             * Append event. payload objek → base64(JSON.stringify). refs = daftar event_id
             * pendahulu (causal). @returns {event_id, seq}.
             */
            append: (feed_id, payload, refs = []) =>
                daemonPost('/feed/append', { feed_id, app, payload: toB64(payload), refs }),
            /** Inventory (event_id + metadata yang dikenal lokal). */
            inventory: (feed_id) => daemonGet(`/feed/inventory?feed_id=${encodeURIComponent(feed_id)}`),
            /** Ambil satu event (payload di-JSON.parse dari base64). */
            get: async (feed_id, event_id) => {
                const ev = await daemonGet(
                    `/feed/get?feed_id=${encodeURIComponent(feed_id)}&event_id=${encodeURIComponent(event_id)}`,
                );
                if (ev && typeof ev.payload === 'string') ev.payload = b64ToJson(ev.payload);
                return ev;
            },
            /** Head(s) feed (event_id terkini; >1 ⇒ fork). */
            heads: (feed_id) => daemonGet(`/feed/heads?feed_id=${encodeURIComponent(feed_id)}`),
            /** Status sinkronisasi feed. */
            status: (feed_id) => daemonGet(`/feed/status?feed_id=${encodeURIComponent(feed_id)}`),
            /**
             * Langgan event masuk feed utk `app` INI. cb({feed_id,event_id,refs,seq,sender,
             * payload}) — payload sudah di-JSON.parse. @returns unsubscribe().
             */
            on: (cb) =>
                p2p.on('feed', (e) => {
                    if (e.app !== app) return;
                    safe(cb, {
                        feed_id: e.feed_id,
                        event_id: e.event_id,
                        refs: e.refs,
                        seq: e.seq,
                        sender: e.sender,
                        payload: b64ToJson(e.payload),
                    });
                }),
            /** Langgan notifikasi fork feed. cb({feed_id,seq,a,b}). @returns unsubscribe(). */
            onFork: (cb) => p2p.on('feed_fork', (e) => safe(cb, e)),
        };
    },

    /**
     * Mailbox terenkripsi point-to-point GENERIK — kurir kirim/terima opaque antar-plugin
     * (DMarket order, DWallet intent, dst). BEDA dari `doc()`: bukan shared-state ter-CRDT.
     * Daemon dial LANGSUNG dulu ke recipient (kalau online), fallback simpan+titip ke swarm —
     * semua opaque (Rust tak pernah tahu isi `payload`, cuma `app` sbg label routing).
     *
     * PENTING (kontrak semantik): delivery **at-least-once, BUKAN exactly-once** — dedupe
     * `(app,id)` daemon dipersist (`mailbox_seen.json`) dan bertahan lintas restart, tapi
     * ia bukan jaminan exactly-once: entrinya ber-TTL dan pengirim boleh mengulang dengan
     * `id` baru. `id` WAJIB unik per **event/state pesan**, dan plugin WAJIB idempoten
     * terhadap payload-nya sendiri berbasis `id`.
     * @param {string} app label pendek unik plugin (mis. 'dmarket', 'dwallet').
     * @returns handle { send, on }
     */
    mailbox(app) {
        return {
            /**
             * Kirim `payload` (JSON-serializable) ke `recipient` (endpoint_id). Fire-and-forget:
             * daemon coba dial langsung lalu fallback relay di background; konfirmasi sungguhan
             * lewat event `delivered` (topic `mailbox:{app}:{id}`), BUKAN return value ini.
             * @param {string} type sub-jenis pesan dalam `app`.
             * @param {string} id id korelasi unik PER EVENT (lihat kontrak at-least-once).
             */
            send: (recipient, type, id, payload) =>
                daemonPost('/mailbox/send', {
                    recipient,
                    app,
                    type,
                    id,
                    payload: typeof payload === 'string' ? payload : JSON.stringify(payload),
                }),
            /**
             * Langgan mailbox masuk utk `app` INI saja. cb({type,id,payload}) — payload sudah
             * di-JSON.parse. @returns unsubscribe().
             */
            on(cb) {
                return p2p.on('mailbox', (e) => {
                    if (e.app !== app) return;
                    let payload = e.payload;
                    try { payload = JSON.parse(e.payload); } catch (_) { /* biarkan mentah */ }
                    safe(cb, { type: e.msg_type, id: e.id, payload });
                });
            },
        };
    },

    /** Kirim file ke peer (endpoint_id). Browser upload byte ke daemon → daemon simpan salinan
     *  lokal (dapat `id`) lalu streaming ke peer via QUIC.
     *  @returns {ok, queued, id, size} — `queued:true` = peer tak terjangkau/tak meng-ack, TAPI
     *  byte sudah aman di daemon pengirim & `id` sudah sah dipakai: catat metadata pesannya,
     *  penerima menarik byte-nya sendiri lewat pullFile begitu pengirim online. Throw hanya
     *  untuk kegagalan sejati (daemon mati, body > MAX_BLOB). */
    async sendFile(peer, file) {
        await ensureInit();
        const mime = encodeURIComponent(file.type || 'application/octet-stream');
        const url = `${daemonBase}/blobs?peer=${encodeURIComponent(peer)}&name=${encodeURIComponent(file.name)}&mime=${mime}`;
        const r = await fetch(url, { method: 'POST', body: file });
        if (!r.ok) throw new Error(`sendFile → ${r.status}`);
        return r.json().catch(() => ({}));
    },

    /** URL unduh file masuk (dipakai penerima setelah event {type:'file'}). */
    fileUrl(id) {
        return `${daemonBase}/blobs/${encodeURIComponent(id)}`;
    },

    /**
     * Pastikan byte `id` tersedia di daemon LOKAL; kalau belum, TARIK dari `peer` (pengirim
     * asli yg selalu simpan salinan) via daemon → store-and-forward "lite" utk file yg
     * dikirim saat penerima offline. @returns {ok, cached?, size?, reason?}.
     *
     * Dua kegagalan yang BEDA artinya (jangan disamakan — menentukan strategi coba-lagi):
     *   reason 'absent'      (404) — peer terjangkau tapi tak punya byte itu. Menunggu tak
     *                                menolong; butuh sumber lain.
     *   reason 'unreachable' (502) — peer sedang offline. Coba lagi saat dia online. */
    async pullFile(peer, id) {
        await ensureInit();
        const url = `${daemonBase}/blobs/pull?peer=${encodeURIComponent(peer)}&id=${encodeURIComponent(id)}`;
        const r = await fetch(url, { method: 'POST' });
        if (!r.ok) {
            return { ok: false, status: r.status, reason: r.status === 404 ? 'absent' : 'unreachable' };
        }
        return r.json().catch(() => ({ ok: false, reason: 'absent' }));
    },

    /** Relay sinyal WebRTC (SDP/ICE) ke peer. Byte media tetap browser↔browser. */
    async signal(peer, data) {
        return daemonPost('/signal', { peer, data });
    },

    // --- control-plane Laravel (kontak, config) ---
    contacts: {
        list: () => laravel('/contacts'),
        // Nama RESMI datang dari nickname yang di-broadcast peer itu sendiri lewat sync,
        // bukan diketik manual. trusted: cuma true dari jalur bukti-fisik (mDNS-neighbor
        // ATAU qrNonce terverifikasi via trust.issueQrNonce()) — lihat
        // docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md §3.
        add: (endpoint_id, trusted, qrNonce) =>
            laravel('/contacts', {
                method: 'POST',
                headers: { 'content-type': 'application/json' },
                body: JSON.stringify({ endpoint_id, trusted: !!trusted, qr_nonce: qrNonce || undefined }),
            }),
        // Override nama lokal (nickname kita). local_name null/kosong menghapus override.
        setLocalName: (endpoint_id, local_name) =>
            laravel(`/contacts/${endpoint_id}/local-name`, {
                method: 'PUT',
                headers: { 'content-type': 'application/json' },
                body: JSON.stringify({ local_name }),
            }),
        remove: (endpoint_id) => laravel(`/contacts/${endpoint_id}`, { method: 'DELETE' }),
        // Cari di direktori kontak (server-side, bisa besar) — dipakai dialog tambah
        // kontak blok "direktori global", bukan list() yang narik semua.
        search: (q, limit) =>
            laravel(`/contacts/search?q=${encodeURIComponent(q)}&limit=${limit || 20}`),
    },

    // Kontak "auto-connect" — preferensi LOKAL daemon (bukan CRDT, tak disync ke
    // peer), lihat docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md §2b.
    pins: {
        list: () => laravel('/pins'),
        set: (endpoint_id, pinned) =>
            laravel(`/pins/${endpoint_id}`, {
                method: 'PUT',
                headers: { 'content-type': 'application/json' },
                body: JSON.stringify({ pinned: !!pinned }),
            }),
    },

    // QR trust-binding — nonce singkat-umur (2 menit), dipasangkan endpoint_id sendiri
    // lalu di-encode ke QR (SettingsDialog). Sisi yang scan verifikasi via P2P.
    trust: {
        issueQrNonce: () => laravel('/trust/qr-nonce', { method: 'POST' }),
    },

    config: {
        // nickname = handle yang di-broadcast presence cache/mDNS, terpisah dari Setting
        // user_display_name (nama onboarding, local-only).
        get: () => laravel('/config'),
        set: ({ relay_url, presence_url, nickname }) =>
            laravel('/config', {
                method: 'PUT',
                headers: { 'content-type': 'application/json' },
                body: JSON.stringify({ relay_url, presence_url, nickname }),
            }),
    },

    // --- discovery daemon-native (runtime state daemon) ---

    /** Peer ditemukan via mDNS di LAN yang sama (live, expire otomatis di sisi daemon). */
    lan: {
        neighbors: async () => {
            const data = await daemonGet('/lan/neighbors');
            return data?.neighbors ?? [];
        },
    },

    /** Cari handle di presence cache publik (opt-in). Daemon yang proxy ke Worker. */
    presence: {
        search: async (handle) => {
            await ensureInit();
            const r = await fetch(`${daemonBase}/presence/search?handle=${encodeURIComponent(handle)}`);
            const data = (await r.json().catch(() => ({}))) || {};
            if (!r.ok) throw new Error(data.error || `presence.search → ${r.status}`);
            return data;
        },
    },
};

export default p2p;
