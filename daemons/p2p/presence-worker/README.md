# Presence Worker (Cloudflare) — cache rotate, bukan direktori permanen

> **Catatan Arsitektur (ADR-218):**
> Sejak berlakunya ADR-218, transport presence bawaan produksi DLabsOS menggunakan endpoint Redis/Valkey KV mandiri (`dietnyaman.co.id:8084`) untuk menghindari limitasi kuota harian Workers KV.
> Direktori ini dipertahankan sebagai **referensi implementasi serverless alternatif** bagi pengembang yang ingin men-deploy infrastruktur presence mandiri di akun Cloudflare Workers pribadi.

Cloudflare Worker kecil yang menampung heartbeat `{endpoint_id, handle}` dari daemon
`p2pd` dengan TTL 120 detik (Workers KV `expirationTtl`) — dipakai fitur "cari handle
online" di dialog Tambah Kontak DChat. Bukan bagian dari binary Rust, deploy-nya
terpisah dan **manual** (butuh akun Cloudflare kamu sendiri).

## Deploy (manual, sekali di awal)

Butuh [Node.js](https://nodejs.org) + `npx` (tak perlu install `wrangler` global).

```bash
cd daemons/p2p/presence-worker
npx wrangler login                              # buka browser, otorisasi akun Cloudflare
npx wrangler kv namespace create PRESENCE       # catat "id" yang dicetak
```

Isi `id` hasil perintah di atas ke `wrangler.toml` (ganti `REPLACE_WITH_KV_NAMESPACE_ID`), lalu:

```bash
npx wrangler deploy
```

Catat URL yang dicetak di akhir (`https://dlabsos-p2p-presence.<subdomain>.workers.dev`) —
itu yang diisi ke field **Presence URL** di pengaturan P2P (`PUT /api/p2p/config`,
lihat `app/Services/P2pService.php::setPresence()`).

## Endpoint

- `POST /heartbeat` `{endpoint_id, handle}` — upsert, TTL 120 detik, auto-expire kalau
  daemon berhenti heartbeat.
- `GET /presence?handle=X` — resolve handle → `{endpoint_id, handle, last_seen}`,
  404 kalau tak ada/sudah expired.

## Trust model

Siapa saja boleh heartbeat (tak ada kontrol akses — keputusan desain eksplisit).
Satu-satunya guard: key KV utama = `endpoint_id`, jadi orang cuma bisa menimpa
entrinya sendiri. Identitas sesungguhnya tetap diverifikasi lewat handshake
kriptografis iroh saat connect — Worker ini cuma bantu MENEMUKAN kandidat
endpoint_id, bukan sumber kebenaran identitas.

## Uji lokal (tanpa deploy)

```bash
npx wrangler dev
```

Lalu isi `presence_url` daemon-mu ke `http://127.0.0.1:8787` (port default `wrangler dev`)
untuk uji coba tanpa deploy publik.
