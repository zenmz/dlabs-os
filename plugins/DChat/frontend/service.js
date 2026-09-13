// service.js — JAHITAN TUNGGAL DChat ↔ core P2P (`ctx.p2p`). SEMUA panggilan p2p lewat sini;
// store & komponen bergantung pada antarmuka `svc`, bukan `ctx.p2p` mentah.
//
// KONTRAK WIRE (JANGAN DIUBAH): app mailbox `dchat` + konvensi doc key
// (`msg:/react:/receipt:`) + derivasi topic — dipakai bersama oleh peer lain di jaringan dan
// oleh offline-fold core (DChatMessageMailboxListener, `p2p:listen`). Format value pesan
// (`{text,replyTo,origin}` / `{file,origin}`) WAJIB dipertahankan persis agar riwayat lama
// tetap terbaca dan peer versi lama tetap bisa saling chat.
//
// topicFor + sha256 dipindah ke lib/ (fungsi murni, unit-testable) — service cuma mengimpor.

import { topicFor } from './lib/topic.js';
import { isLockedValue } from './lib/crypto.js';

export function createDchatService(p2p) {
    // Identitas diri di-cache (dipakai menyusun key doc `msg:/react:/receipt:`).
    let selfId = null;
    async function self() {
        if (!selfId) selfId = await p2p.identity();
        return selfId;
    }

    // Timestamp strictly-increasing per klien (identitas pesan dalam key doc). Kalau dua send
    // terjadi dalam milidetik yang sama, dorong +1 supaya key tak bertabrakan.
    let lastTs = 0;
    function nextTs() {
        const now = Date.now();
        lastTs = now > lastTs ? now : lastTs + 1;
        return lastTs;
    }

    // Guard receipt lokal: 'read' menang atas 'delivered' — jangan tulis balik 'delivered' kalau
    // kita sudah pernah menulis 'read' utk pesan yang sama (LWW bisa keburu meng-clobber kalau
    // urutan tulis kebalik). Key = `${topic}:${msgAuthor}:${msgTs}`.
    const RECEIPT_RANK = { delivered: 1, read: 2 };
    const receiptSent = {};
    async function writeReceipt(topic, author, ts, kind) {
        const k = `${topic}:${author}:${ts}`;
        if ((RECEIPT_RANK[receiptSent[k]] ?? 0) >= RECEIPT_RANK[kind]) return;
        receiptSent[k] = kind;
        const id = await self();
        return p2p.doc(topic).put(`receipt:${id}:${author}:${ts}`, kind);
    }

    return {
        // — identitas & koneksi —
        identity: () => p2p.identity(),
        status: p2p.status, // Svelte store (dibaca via .subscribe)
        connectedPeers: p2p.connectedPeers, // Svelte store Set<endpoint_id>
        pinnedLinks: p2p.pinnedLinks, // Svelte store Map<endpoint_id,{connected,path}>
        on: (type, cb) => p2p.on(type, cb),

        // — percakapan: chat DIBANGUN di atas pipa `doc()` generik kernel (buta-domain).
        //   msg → {text,replyTo,origin,edited?}; react → emoji string; receipt → 'delivered'|'read'. —
        join: (topic, members) => p2p.doc(topic).join(members),
        // Daftarkan kunci enkripsi topik. 1:1: {peer} (ECDH); grup: {keyHex}. Dipanggil store
        // saat buka percakapan sebelum muat riwayat.
        setDocKey: (topic, opts) => p2p.doc(topic).setKey(opts),
        // msg:{selfId}:{ts} = {text, replyTo, origin}. DUAL-CARRY (1:1): selain tulis ke doc/CRDT,
        // pesan 1:1 DITITIPKAN lewat mailbox store-and-forward bila `peer` diberikan — supaya
        // SAMPAI walau penerima offline/app tertutup. Penerima fold balik ke doc dgn key
        // deterministik yang SAMA → merge LWW idempoten. Grup (tanpa `peer`) tetap murni doc.
        send: async (topic, text, replyTo, peer) => {
            const id = await self();
            const ts = nextTs();
            const replyMeta = replyTo ? { author: replyTo.author, ts: replyTo.ts } : null;
            await p2p.doc(topic).put(`msg:${id}:${ts}`, { text, replyTo: replyMeta, origin: 'human' });
            if (peer) {
                p2p.mailbox('dchat')
                    .send(peer, 'msg', `${id}:${ts}`, { topic, author: id, ts, text, replyTo: replyMeta })
                    .catch(() => { /* transport gagal → tetap ada jalur doc/gossip; status jujur dari ACK */ });
            }
            return { author: id, ts };
        },
        // Rekam pesan FILE/voice ke doc CRDT (persisten). Byte sudah dikirim via sendFile; di sini
        // cuma METADATA + id content-addressed. Dual-carry mailbox supaya sampai walau offline.
        sendFileMessage: async (topic, file, peer) => {
            const id = await self();
            const ts = nextTs();
            await p2p.doc(topic).put(`msg:${id}:${ts}`, { file, origin: 'human' });
            if (peer) {
                p2p.mailbox('dchat').send(peer, 'msg', `${id}:${ts}`, { topic, author: id, ts, file })
                    .catch(() => {});
            }
            return { author: id, ts };
        },
        // Fold pesan yang tiba via mailbox (kurir keandalan 1:1) ke doc lokal — key deterministik
        // `msg:{author}:{ts}` sama dgn jalur gossip → idempoten. Masuk pipeline onChange biasa.
        // @returns unsubscribe().
        onMailboxMsg: (cb) =>
            p2p.mailbox('dchat').on((e) => {
                if (e.type !== 'msg') return;
                const p = e.payload || {};
                if (p.topic && p.author && p.ts != null) {
                    const val = p.file
                        ? { file: p.file, origin: 'human' }
                        : { text: p.text, replyTo: p.replyTo || null, origin: 'human' };
                    p2p.doc(p.topic).put(`msg:${p.author}:${p.ts}`, val).catch(() => {});
                }
                cb?.(e);
            }),
        // Edit pesan SENDIRI (overwrite LWW pada key asli). Pertahankan field lain dari value
        // existing supaya edit tak menghapusnya.
        editMessage: async (topic, ts, text) => {
            const id = await self();
            const key = `msg:${id}:${ts}`;
            const existing = (await p2p.doc(topic).get(key)) || {};
            return p2p.doc(topic).put(key, { ...existing, text, edited: true });
        },
        // react:{msgAuthor}:{msgTs}:{selfReactor} = emoji. 'remove' → hapus key.
        react: async (topic, msgAuthor, msgTs, emoji, op = 'add') => {
            const id = await self();
            const key = `react:${msgAuthor}:${msgTs}:${id}`;
            if (op === 'remove') return p2p.doc(topic).del(key);
            return p2p.doc(topic).put(key, emoji);
        },
        // receipt:{selfId}:{author}:{ts} = 'read'. 'read' menang atas 'delivered'.
        markRead: (topic, author, ts) => writeReceipt(topic, author, ts, 'read'),
        markDelivered: (topic, author, ts) => writeReceipt(topic, author, ts, 'delivered'),
        crdtHistory: (topic) => crdtHistory(p2p, topic, self),
        // Enumerasi topic doc yang punya entri (buta-domain). Dipakai utk surface percakapan 1:1
        // yang pesannya di-fold saat app tertutup. @returns [{topic, count}].
        listDocs: () => p2p.listDocs(),
        // Lupakan seluruh riwayat satu percakapan di perangkat ini (hapus doc + cabut langganan).
        // Lokal saja — lihat kontraknya di kernel/p2p/client.js `doc(topic).forget()`.
        //
        // Daemon menjawab HTTP 200 dengan `ok:false` + `galat` kalau berkasnya gagal dihapus
        // (langganannya TETAP dicabut — ia sengaja tak berhenti separuh jalan). `daemonPost`
        // cuma melempar pada status non-2xx, jadi tanpa pemeriksaan ini kegagalannya sama tak
        // terlihatnya seperti sebelum jawaban jujur itu ada.
        forgetDoc: async (topic) => {
            const r = await p2p.doc(topic).forget();
            if (r && r.ok === false) throw new Error(r.galat || 'gagal menghapus riwayat percakapan');
            return r;
        },

        // Langgan perubahan doc SEMUA topic (routing by topic di store). value sudah di-JSON.parse;
        // value=null ⇒ key dihapus. cb({topic, key, value}).
        onChange: (cb) =>
            p2p.on('change', (e) => {
                let value = e.value;
                if (value != null) { try { value = JSON.parse(value); } catch (_) { /* raw */ } }
                cb({ topic: e.topic, key: e.key, value: value ?? null });
            }),

        // — kontak (proxy directory CRDT daemon; identifier = endpoint_id) —
        contacts: p2p.contacts,
        // — kontak "auto-connect" (preferensi lokal daemon, bukan CRDT) —
        pins: p2p.pins,
        // — QR trust-binding (nonce challenge-response) —
        trust: p2p.trust,

        // — config core (nickname broadcast presence/mDNS) —
        getConfig: () => p2p.config.get(),
        setNickname: async (nickname) => {
            const current = await p2p.config.get();
            return p2p.config.set({ relay_url: current.relay_url, presence_url: current.presence_url, nickname });
        },

        // Jalur HUMAN→AI proxy (toggle "biarkan asistenku membalas saat aku away"). Domain DChat
        // murni (kernel P2P buta-domain), dilayani langsung ke control-plane Laravel.
        getDelegateConfig: () => laravelP2p('/delegate-config'),
        setDelegateEnabled: (enabled) =>
            laravelP2p('/delegate-config', {
                method: 'PUT',
                headers: { 'content-type': 'application/json' },
                body: JSON.stringify({ enabled }),
            }),

        // — simplifikasi kontak pertama: nearby LAN (mDNS) & cari handle (presence cache) —
        lan: p2p.lan,
        presence: p2p.presence,

        // — transfer file (blob, direct-only) —
        sendFile: (peer, file) => p2p.sendFile(peer, file),
        fileUrl: (id) => p2p.fileUrl(id),
        // Tarik byte file dari pengirim (store-and-forward "lite"). Return {ok, cached?, size?}.
        pullFile: (peer, id) => p2p.pullFile(peer, id),

        // — signaling WebRTC (dipakai CallPanel) —
        signal: (peer, data) => p2p.signal(peer, data),
        iceServers: () => p2p.iceServers?.() ?? [],

        // — derivasi topic (domain, bukan transport) —
        topicFor,
    };
}

// Control-plane Laravel (kontak/config/delegate) — dipakai langsung dari seam ini utk konsep
// yang TAK ada di kernel P2P buta-domain (mis. delegate proxy AI). Route `/api/p2p/*` = core,
// CSRF-exempt.
async function laravelP2p(path, opts = {}) {
    const r = await fetch(`/api/p2p${path}`, { credentials: 'same-origin', ...opts });
    if (!r.ok) throw new Error(`p2p api ${path} → ${r.status}`);
    return r.json().catch(() => ({}));
}

// Rekonstruksi riwayat percakapan dari entri doc CRDT — FOLD key `msg:`/`react:`/`receipt:`
// jadi daftar pesan. Bentuk output: [{author,text,ts,edited,replyTo,file,reactions,origin,
// status?,readBy?}]. reactions = { reactor: emoji }.
// Diekspor semata-mata supaya bisa diuji langsung (lib/__tests__/history.test.js): inilah
// fungsi yang menentukan URUTAN dan KETUNGGALAN pesan yang dilihat user. Dua mode gagalnya —
// pesan tampil dobel, dan pesan tampil di tempat yang salah saat jam pengirim melenceng —
// tak menghasilkan error apa pun, jadi hanya uji yang bisa menangkapnya.
export async function crdtHistory(p2p, topic, self) {
    const myId = await self();
    const entries = await p2p.doc(topic).entries();
    const msgs = new Map();       // `${author}:${ts}` → pesan
    const reactions = {};         // `${author}:${ts}` → { reactor: emoji }
    const receipts = {};          // `${author}:${ts}` → { read:Set, delivered:Set }

    for (const [key, val] of Object.entries(entries)) {
        if (key.startsWith('msg:')) {
            // msg:{author}:{ts} (endpoint_id hex tanpa ':', jadi split aman).
            const p = key.split(':');
            const author = p[1];
            const ts = Number(p[2]);
            const v = val || {};
            msgs.set(`${author}:${ts}`, {
                author,
                locked: isLockedValue(val),
                text: v.text ?? '',
                ts,
                edited: !!v.edited,
                replyTo: v.replyTo || null,
                file: v.file || null, // pesan file/voice — metadata persisten di doc
                origin: v.origin === 'ai_proxy' ? 'ai_proxy' : 'human',
            });
        } else if (key.startsWith('react:')) {
            // react:{msgAuthor}:{msgTs}:{reactor} = emoji
            if (val == null) continue;
            const p = key.split(':');
            const rk = `${p[1]}:${p[2]}`;
            (reactions[rk] ||= {})[p[3]] = val;
        } else if (key.startsWith('receipt:')) {
            // receipt:{reader}:{msgAuthor}:{msgTs} = 'read'|'delivered'
            if (val == null) continue;
            const p = key.split(':');
            const reader = p[1];
            const rk = `${p[2]}:${p[3]}`;
            const r = (receipts[rk] ||= { read: new Set(), delivered: new Set() });
            if (val === 'read') r.read.add(reader);
            else if (val === 'delivered') r.delivered.add(reader);
        }
    }

    const out = [];
    for (const [rk, m] of msgs) {
        const rx = reactions[rk];
        if (rx) m.reactions = rx;
        // Status pesan SENDIRI dari receipt (ratio grup dikoreksi live oleh onRead di store).
        if (m.author === myId) {
            const rc = receipts[rk];
            if (rc && rc.read.size) { m.status = 'read'; m.readBy = new Set(rc.read); }
            else if (rc && rc.delivered.size) { m.status = 'delivered'; }
            else m.status = 'sent';
        }
        out.push(m);
    }
    out.sort((a, b) => a.ts - b.ts);
    return out;
}
