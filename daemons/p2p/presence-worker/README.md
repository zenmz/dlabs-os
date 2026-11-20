# Presence Worker (Cloudflare)

Optional serverless reference implementation of the presence service: a small Cloudflare Worker that holds `{endpoint_id, handle}` heartbeats from the `p2pd` daemon with a 120 s TTL (Workers KV `expirationTtl`). Used by "find online handle" in the DChat Add Contact dialog. Read only if you want to self-deploy presence on your own Cloudflare account.

The production default is a standalone Redis/Valkey KV endpoint (`dietnyaman.co.id:8084`), chosen to avoid the Workers KV daily quota. This directory is not part of the Rust binary; deploy is separate and **manual** (needs your own Cloudflare account).

## Deploy (manual, once)

Needs [Node.js](https://nodejs.org) + `npx` (no global `wrangler`).

```bash
cd daemons/p2p/presence-worker
npx wrangler login                              # opens browser, authorizes Cloudflare account
npx wrangler kv namespace create PRESENCE       # note the printed "id"
```

Put that `id` into `wrangler.toml` (replace `REPLACE_WITH_KV_NAMESPACE_ID`), then:

```bash
npx wrangler deploy
```

Note the printed URL (`https://dlabsos-p2p-presence.<subdomain>.workers.dev`); enter it in the **Presence URL** field of P2P settings (`PUT /api/p2p/config`, see `app/Services/P2pService.php::setPresence()`).

## Endpoints

- `POST /heartbeat` `{endpoint_id, handle}`: upsert, TTL 120 s, auto-expires when the daemon stops heartbeating.
- `GET /presence?handle=X`: resolves handle → `{endpoint_id, handle, last_seen}`; 404 if absent/expired.

## Trust model

Anyone may heartbeat (no access control, by design). The only guard: the KV key is `endpoint_id`, so one can only overwrite one's own entry. Real identity is verified by the iroh cryptographic handshake on connect; the Worker only helps FIND candidate endpoint_ids and is not an identity source.

## Local test (no deploy)

```bash
npx wrangler dev
```

Set the daemon's `presence_url` to `http://127.0.0.1:8787` (default `wrangler dev` port).
