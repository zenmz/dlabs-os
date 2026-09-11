# Ketahanan, Trust Model Kernel & NAT/Relay

> Index folder: [`README.md`](README.md).

## Ketahanan & trust model (kernel)

Beberapa jaminan penting yang gampang keliru dianggap "gratis":

- **Tulisan disk atomik.** `identity.key`, `config.json`, & semua dokumen CRDT ditulis via
  `atomic_write` (`{path}.tmp` → `rename`) — sifat merge Automerge TAK menolong kalau file di
  disk-nya sendiri separuh tertulis. Tanpa ini, crash di tengah tulis identity bisa mem-*brick*
  daemon permanen (kehilangan `endpoint_id` = tak terjangkau siapa pun).
- **SSE tak menelan event diam-diam.** Kalau broadcast internal men-drop event (`Lagged`),
  **daemon sendiri** yang memulihkan: `resync_topic()` menarik ulang dari peer (dengan debounce
  `LAGGED_RESYNC_DEBOUNCE_MS`), dan hasilnya sampai ke konsumen sebagai event `change` biasa.
  **Tidak ada event `{type:'resync'}`** — jangan menulis handler untuknya. Pemulihannya nyata
  karena CRDT tetap lengkap (daemon selalu persist saat menerima, independen dari SSE ke browser).
- **Gating sync CRDT (per-jenis).** Handler sync hanya menerima merge untuk topic yang
  **sedang di-subscribe DAN cocok jenisnya** — mencegah peer membuat/menyuntik dokumen
  sembarang-topic atau jenis-salah ke disk.
- **Gating file masuk.** Handler blob hanya menerima file dari peer yang **berbagi topic yang
  sudah kita join** (dicek via `remote_id` koneksi yang diverifikasi iroh — otentikasi nyata).
  Ditolak SEBELUM body dibaca → cegah peer sembarang mengisi disk/memori.
- **Gating signaling (anti call-injection).** Handler `signal` (`signal.rs`) hanya menerima
  SDP/ICE dari peer yang sudah jadi **kontak dikenal** (`contacts.is_known(from)`, dicek via
  `remote_id` terverifikasi iroh) — orang asing tak bisa inject offer (spam call) atau
  memanipulasi ICE. Pola sama gating blob.
- **Perms file kunci 0600 juga saat LOAD.** `set_permissions_0600` (`util.rs`/`crypto.rs`/
  `ca.rs`) dipanggil bukan cuma saat MEMBUAT `identity.key`/`ca.key`/cert, tapi juga saat
  **membaca file lama** — merapikan perms file yang dibuat versi lama sebelum aturan 0600 ada.
- **Batasan yang disadari (tanpa signing di doc/gossip lama).** Payload gossip/doc generik
  tidak wajib ditandatangani (beda dari `mailbox`, yang wajib sig ed25519) — trust model
  tiap pipa berbeda, lihat kontrak masing-masing pipa
  ([`40-mailbox.md`](40-mailbox.md), [`50-feed.md`](50-feed.md)). Plugin yang butuh
  anti-spoofing penuh tandatangani payload-nya sendiri di dalam value opaque.

## Auto-connect keep-alive (pin) — WS-C

Kontak yang di-toggle **auto-connect** ("pin", preferensi LOKAL, lihat `pins.rs` &
[`45-p2p-global-directory-sync.md`](../../../10-planning/45-p2p-global-directory-sync.md) §2b)
**koneksinya ditahan HIDUP**, bukan sekadar metadata contact-sync yang di-refresh:

- **`spawn_pin_keepalive`** (`tasks.rs`) menahan `Connection` iroh ke tiap pin + ping ringan
  (`PING_ALPN`) tiap `PIN_KEEPALIVE_INTERVAL` (~20s) — sekaligus keep-alive NAT/relay (cegah
  idle-timeout). Reuse koneksi hidup kalau ping lolos; else dial ulang & tahan. Pin dicabut →
  koneksi dilepas + status dibersihkan. Pin = "tim saya" (kecil, bounded — §2b), jadi koneksi
  persisten wajar; **TIDAK** ke seluruh direktori.
- **State `pinned_links`** (`state.rs`, `PinLink{connected, path, last_ok}`) diisi task ini;
  `connected` = koneksi iroh SEDANG hidup (bukan cuma pernah ke-sync). `path` = jalur transport
  aktif (`direct`/`relay`/`mixed`/`unknown`).
- **`GET /pins/status`** (`pins.rs`) expose snapshot `pinned_links`; transisi connected
  dipancarkan via event SSE **`pin_status`** `{peer, connected}`. FE (`client.js`) simpan store
  reaktif `pinnedLinks` (fetch snapshot tiap SSE connect + mirror event) → status 3-tingkat
  konsumen (mis. DChat): `auto_live` (pin & keep-alive hidup) / `auto_idle` (pin tapi belum
  tersambung, "menyambung…") / online / offline.
- **Bobot bukti tiap tingkat TIDAK sama, dan konsumen wajib tahu itu.** `auto_live` bersandar
  pada pong keepalive nyata; tingkat `online` cuma **turunan** `NeighborUp`/`NeighborDown`
  yang terbukti bisa basi/bohong dua arah. Karena itu DChat melabelinya "terlihat daring",
  bukan "tersambung". Di atas semuanya ada prasyarat KIRIM yang terpisah: tanpa `enc_pubkey`
  lawan di direktori, `send_mailbox` pasti menolak (ECDH butuh kunci lawan) — seberapa pun
  "online" angkanya. Bukti hidup yang persisten (bukan snapshot) hidup di `liveness.json`,
  lihat [`20-contacts-directory.md`](20-contacts-directory.md) §Liveness & ghost pruning.

## NAT, relay & signaling media

Uji lapangan (3 lokasi × skenario): NAT↔publik, NAT↔cone-NAT, cone↔cone **hole-punch ke
direct**; **symmetric↔symmetric jatuh ke relay** (tetap tersambung). Konsekuensi desain:
**self-host `iroh-relay` + coturn WAJIB** untuk populasi symmetric/CGNAT. Relay & ICE
**configurable** — default relay n0 (mode-1), ganti ke self-host (mode-2) via `config/p2p.php`
/ Setting `p2p_config` (P2pService menulis `config.json`, daemon apply saat restart).

> **Gotcha jaringan — filter DNS bisa mem-blok relay n0.** Keandalan relay default bergantung
> jaringan host tak mem-blok domain `*.relay.n0.iroh.link` / `dns.iroh.link`. Pada jaringan
> ber-**FortiGuard (Fortinet SDNS)**, domain itu bisa di-blok di lapisan DNS → diarahkan ke
> block-page yang menyodorkan cert `CA:TRUE` → rustls tolak sebagai `CaUsedAsEndEntity`, daemon
> gagal konek relay + pkarr. Gejala: contact-sync timeout & mailbox stuck queued ke peer non-LAN,
> walau keepalive pin kadang tetap "terhubung" via jalur yang lolos (status menyesatkan). Fix
> durabel = **self-host relay (mode-2)** atau whitelist `*.iroh.link`. Detail + bukti:
> [`plugins/DChat/docs/20260730-dchat-p2p-multipeer-testing.yml`](../../../../plugins/DChat/docs/20260730-dchat-p2p-multipeer-testing.yml)
> id `host-relay-blocked-by-fortiguard-dns`.

Media (call/screen/voice) sepenuhnya **WebRTC di browser** — kernel cuma menyediakan **relay
signaling opaque** (ALPN signal, `POST /signal`, event `signal`; daftar server ICE ikut di
respons `GET /api/p2p/info` sebagai field `ice` — **tak ada endpoint `/api/p2p/ice`**). iroh tak menyentuh byte media sama sekali. Kontrak field/state-machine call
= perilaku plugin, lihat README plugin konsumen (mis.
[`plugins/DChat/README.md`](../../../../plugins/DChat/README.md)).

> **Secure context WAJIB untuk media.** `getUserMedia`/`getDisplayMedia` hanya jalan di HTTPS
> atau `localhost`/`127.0.0.1`. Akses workspace via `http://IP:port` (non-localhost) = insecure
> → `navigator.mediaDevices` undefined → call mati. Untuk akses REMOTE dgn call: reverse proxy
> **Caddy satu-origin** (`.deploy/docker/Caddyfile`, overlay `docker-compose.https.yml`) yang
> mem-proxy app + `/__p2pd` + `/__metricsd` di bawah satu origin TLS → secure context + tanpa
> mixed-content/CORS. Cert CA internal (self-signed, ber-SAN `PUBLIC_HOST`; `default_sni` wajib
> utk akses by-IP karena SNI tak dikirim untuk IP literal). Alternatif uji: tunnel ke
> `http://localhost`. **TURN (coturn)** untuk symmetric NAT digenerate `P2pService::iceServers()`
> sbg kredensial time-limited (skema REST `use-auth-secret`) bila `P2P_TURN_URLS`+`P2P_TURN_SECRET`
> di-set. Jalur voice/video/screen-share sudah terverifikasi live antar dua peer nyata (ICE `direct`).

> **`PUBLIC_HOST` wajib untuk browser remote, bukan cuma untuk TLS by-IP.** Kalau peer
> container (homelab/VPS) diakses dari browser di **mesin lain**, container harus di-launch
> dengan `PUBLIC_HOST=<IP host Docker>` (lihat `docker-compose.yml` & [`.deploy/docker/README.md`](../../../../.deploy/docker/README.md)).
> Tanpa itu `P2P_DAEMON_BASE_PUBLIC`/`P2P_ALLOW_ORIGIN` default ke `127.0.0.1` → browser remote
> tak bisa fetch daemon `/identity` (unreachable + CORS blok) → `svc.identity()` null →
> **`myId=null`** → `refreshContacts` skip `topicByContact` → `buildConvList` tak bentuk
> percakapan → klik "Obrolan baru" jadi **no-op senyap total**, ditambah widget metrics mati
> dan realtime SSE mati. Gejala diagnostik: localStorage menyimpan key `dchat.known.null`. Ini
> **akar** yang berbeda dari no-op di host `:5758` yang murni butuh `startDirect` — browser
> sama-mesin dengan daemon (host `:5758`, atau `localhost:15758` di Docker host) tak
> terdampak sama sekali. Mekanisme `daemon_base_public` memang didesain untuk kasus ini
> (bukan bug kode).
