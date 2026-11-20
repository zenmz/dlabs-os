// Cloudflare Worker: presence cache for DLabsOS P2P.
// Entries carry a short KV TTL and are refreshed by `p2pd` heartbeats, so they expire on their own.
// Anyone may heartbeat; the primary key is endpoint_id so nobody can overwrite another endpoint's entry.
// Identity is still verified by the iroh handshake; this only helps find candidates.

// Daemon heartbeats hourly (HEARTBEAT_INTERVAL in tasks.rs; the KV free tier allows 1000 writes/day).
// The 90-minute TTL (1.5x interval) absorbs network jitter.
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
        return json({ error: 'body must be JSON' }, 400);
    }

    const endpointId = String(body.endpoint_id || '').trim().toLowerCase();
    const handle = body.handle == null ? null : String(body.handle).trim();

    if (!ENDPOINT_ID_RE.test(endpointId)) {
        return json({ error: 'endpoint_id must be 64 hex characters' }, 400);
    }
    if (handle && handle.length > MAX_HANDLE_LEN) {
        return json({ error: `handle max ${MAX_HANDLE_LEN} characters` }, 400);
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
        return json({ error: 'query param handle is required' }, 400);
    }

    const endpointId = await env.PRESENCE.get(`handle:${handle}`);
    if (!endpointId) {
        return json({ error: 'not found / expired' }, 404);
    }
    const raw = await env.PRESENCE.get(endpointId);
    if (!raw) {
        return json({ error: 'tidak ditemukan / sudah expired' }, 404);
    }
    return json(JSON.parse(raw));
}

// Online candidates for directory bootstrap; `handle:*` keys are lookup indexes, not records, so they are skipped.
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
