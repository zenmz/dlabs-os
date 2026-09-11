// Cloudflare Worker — presence cache untuk P2P DLabsOS.
//
// Bukan direktori permanen: tiap entri disimpan dengan TTL pendek (Workers KV
// `expirationTtl`) dan di-refresh oleh heartbeat daemon `p2pd` (lihat main.rs,
// task heartbeat di `run()`). Kalau daemon berhenti heartbeat, entri hilang
// sendiri — "rotate", bukan basi.
//
// Siapa saja boleh heartbeat (keputusan desain: tak ada kontrol akses). Satu-satunya
// guard: key KV utama = endpoint_id (bukan handle), jadi orang cuma bisa menimpa
// entrinya sendiri, tak bisa menimpa entri endpoint_id lain. Trust identitas
// sesungguhnya tetap diverifikasi lewat handshake kriptografis iroh saat connect —
// Worker ini cuma bantu MENEMUKAN kandidat endpoint_id, bukan sumber kebenaran identitas.

// Heartbeat daemon 1 jam (lihat daemons/p2p/src/tasks.rs::HEARTBEAT_INTERVAL —
// Workers KV free tier cuma 1000 write/hari, interval yang jauh lebih pendek habis
// kuotanya sendirian). TTL dikasih buffer 90 menit (1.5x interval) supaya jitter/delay
// jaringan tidak bikin entri expired duluan sebelum heartbeat berikutnya sempat nyampe.
const TTL_SECONDS = 90 * 60;
const ENDPOINT_ID_RE = /^[0-9a-f]{64}$/;
const MAX_HANDLE_LEN = 64;
const LIST_MAX = 200;

function json(body, status = 200) {
    return new Response(JSON.stringify(body), {
        status,
        headers: { 'content-type': 'application/json', 'access-control-allow-origin': '*' },
    });
}

async function handleHeartbeat(request, env) {
    let body;
    try {
        body = await request.json();
    } catch {
        return json({ error: 'body harus JSON' }, 400);
    }

    const endpointId = String(body.endpoint_id || '').trim().toLowerCase();
    const handle = body.handle == null ? null : String(body.handle).trim();

    if (!ENDPOINT_ID_RE.test(endpointId)) {
        return json({ error: 'endpoint_id harus 64 karakter hex' }, 400);
    }
    if (handle && handle.length > MAX_HANDLE_LEN) {
        return json({ error: `handle maks ${MAX_HANDLE_LEN} karakter` }, 400);
    }

    const lastSeen = Date.now();
    const record = { endpoint_id: endpointId, handle: handle || null, last_seen: lastSeen };

    await env.PRESENCE.put(endpointId, JSON.stringify(record), { expirationTtl: TTL_SECONDS });
    if (handle) {
        await env.PRESENCE.put(`handle:${handle}`, endpointId, { expirationTtl: TTL_SECONDS });
    }

    return json({ ok: true });
}

async function handleSearch(request, env) {
    const url = new URL(request.url);
    const handle = (url.searchParams.get('handle') || '').trim();
    if (!handle) {
        return json({ error: 'query param handle wajib diisi' }, 400);
    }

    const endpointId = await env.PRESENCE.get(`handle:${handle}`);
    if (!endpointId) {
        return json({ error: 'tidak ditemukan / sudah expired' }, 404);
    }
    const raw = await env.PRESENCE.get(endpointId);
    if (!raw) {
        return json({ error: 'tidak ditemukan / sudah expired' }, 404);
    }
    return json(JSON.parse(raw));
}

// Daftar kandidat online — bukan direktori kontak, cuma jembatan buat node baru
// nemuin siapa saja yang lagi heartbeat (dipakai buat bootstrap sync desentralisasi
// di sisi daemon, lihat `daemons/p2p/src/tasks.rs::spawn_directory_bootstrap`).
// Key `handle:*` sengaja dibuang dari hasil (itu index lookup, bukan record utama).
async function handleList(request, env) {
    const out = [];
    let cursor;
    do {
        const page = await env.PRESENCE.list({ cursor });
        for (const key of page.keys) {
            if (!ENDPOINT_ID_RE.test(key.name)) continue;
            const raw = await env.PRESENCE.get(key.name);
            if (!raw) continue;
            out.push(JSON.parse(raw));
            if (out.length >= LIST_MAX) break;
        }
        cursor = page.list_complete ? null : page.cursor;
    } while (cursor && out.length < LIST_MAX);

    return json({ candidates: out });
}

export default {
    async fetch(request, env) {
        const url = new URL(request.url);
        if (request.method === 'POST' && url.pathname === '/heartbeat') {
            return handleHeartbeat(request, env);
        }
        if (request.method === 'GET' && url.pathname === '/presence') {
            return handleSearch(request, env);
        }
        if (request.method === 'GET' && url.pathname === '/presence/list') {
            return handleList(request, env);
        }
        return json({ error: 'not found' }, 404);
    },
};
