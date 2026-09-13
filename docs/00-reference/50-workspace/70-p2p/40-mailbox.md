# Pipa `mailbox()` — Point-to-Point Generik

> Index folder: [`README.md`](README.md). Untuk kontrak route persis, lihat
> [`10-transport-api.md`](10-transport-api.md) §Empat pipa.

Lapisan fabric generik sejajar `doc()`/`feed()` — beda kebutuhan: kirim SATU payload
domain-opaque ke SATU recipient tertentu (bukan shared state banyak-pembaca). **Standar
kernel resmi** — plugin P2P apa pun yang butuh kirim payload opaque ke satu peer WAJIB
memakai ini, bukan bikin ALPN/wire sendiri. Latar belakang & keputusan lengkap:
[P2P sebagai Mesh Fabric §8](../../../10-planning/30-p2p-mesh-fabric.md#8-lapisan-ketiga-ctxp2pmailbox--mailbox-generik-point-to-point-2026-07-25-diimplementasikan).

## Kontrak

- **Modul `daemons/p2p/src/mailbox.rs`** — berdiri sendiri, tak menyambung ke state chat.
  Rust **tidak pernah tahu arti `app`/`type`** — diperlakukan opaque, cuma dipakai apa
  adanya utk label event SSE/receipt-topic, tak pernah jadi kondisi percabangan kode
  (interpretasi isi 100% di plugin JS/PHP).
- **Dua ALPN**: `dlabsos/p2p/mailbox/0` (dial langsung, recipient online — satu round-trip
  bidirectional kirim+ack) dan `dlabsos/p2p/mailbox-relay/0` (store-and-forward fallback
  kalau dial langsung gagal/timeout — simetris proxy vs penerima akhir dibedakan
  `wire.recipient == self_id`).
- **Dua bentuk ciphertext di kabel** — `Vec<u8>` diserialisasi serde_json jadi
  **array angka** (~4 byte kabel per byte muatan), jadi satu bentuk saja tak cukup: dengan
  plafon baca 512 KB, payload di atas ~120 KB tak bisa mendarat walau `MAX_PAYLOAD_BYTES`
  mengiklankan 400 KB — penerima gagal `read_to_end`, menutup koneksi tanpa balasan, dan
  pengirim menyangka dial gagal. Karena itu: muatan ≤100 KB memakai `ciphertext`, muatan
  besar memakai `c64` (base64, ~1,34×), dan plafon amplop 2 MiB. Tanda tangan menutup
  ciphertext **mentah**, jadi identik untuk kedua bentuk. Ambangnya dipilih supaya satu-satunya
  pesan yang memakai bentuk baru adalah pesan yang pada peer lama toh tak akan mendarat; peer
  lama yang menerimanya membaca `ciphertext` kosong lalu menolaknya di verifikasi tanda tangan
  (gagal bersih — terbukti hidup: `healthz` ok, identitas utuh, nol panic).
- **Enkripsi & signature** — ECDH X25519 + ChaCha20-Poly1305, signing pakai identitas
  ed25519 transport. `sender_enc_pubkey` (kunci ECDH pengirim) **ikut di `signing_bytes`** →
  tak bisa ditukar MITM di kabel (penerima derive shared key dari kunci yang sudah
  ter-cover tanda tangan). `app`/`type`/`id`/`payload` semua DI DALAM plaintext terenkripsi —
  proxy relay tak pernah tahu app apa yang lewat.
- **Idempotensi** — dedupe `(app,id)` di penerima akhir (`SeenSet`, cap+evict FIFO
  `MAX_SEEN_ENTRIES=4096`); jalur direct+relay dobel atau proxy dobel tak menghasilkan emit
  ganda. `SeenSet` **DIPERSIST** ke `mailbox_seen.json` (`load_or_create`, `atomic_write`) →
  dedupe TAK reset saat daemon restart (anti-replay pasca-restart, lihat kontrak semantik).
- **Retry** — pengirim yang gagal dial langsung menyimpan lokal + titip swarm (maks 3
  kandidat kontak); tick periodic ikut coba-ulang kirim ke kandidat yang match.
- **Pendaratan durable di penerima** (`mailbox_inbox/`, 2026-08-16) — titipan ditulis ke disk
  **sebelum** dedupe ditandai dan sebelum SSE dipancarkan, meniru custody: byte mendarat
  dulu, `emit()` cuma pemberitahuan. Urutannya `verify → decrypt → seen.contains (BACA saja)
  → inbox.insert → seen.insert_if_new → emit`, dan **tak boleh ditukar**: kalau penandaan
  dipersist lebih dulu lalu proses mati sebelum berkas ditulis, pesannya tak ada di mana-mana
  dan kiriman ulang pengirim dijawab "duplikat" — persis kehilangan yang inbox ini dibangun
  untuk menutup. Gagal menulis → penerima menjawab **error**, dan karena dedupe belum
  ditandai, retry pengirim punya jalan masuk tanpa perlu melonggarkan apa pun. Isi yang
  disimpan **plaintext** (`app`/`msg_type`/`id`/`payload`/`sender`), bukan amplop terenkripsi.
- **Kuota inbox: menolak, bukan menggusur.** Plafon 50MB total + **jatah 5MB per pengirim**;
  titipan yang tak muat dijawab error (pengirim menahan outbox-nya, TTL 7 hari, dan mencoba
  lagi tiap tick). Menggusur yang lama akan membuat siapa pun yang bisa menjangkau kita
  membuang order/bundle lisensi sah yang belum diambil hanya dengan mengirim sampah — dan
  kehilangannya permanen karena dedupe menolak kiriman ulang yang sah. Nama berkas
  `{16 hex pertama sender}-{sha256(app\0id)}.json`: prefiks pengirim membuat jatah bisa
  dihitung dari metadata saja, hash menutup `app`/`id` yang datang dari plaintext pengirim
  (tak boleh menyentuh path apa adanya). **Titipan pertama yang mendarat menang** — tulisan
  berikutnya untuk `(app,id)` sama tak menimpanya, sebab `SeenSet` hanya memuat 4096 entri
  dan sesudah entri tergulung keluar pengirim LAIN bisa memakai `(app,id)` yang sama. TTL
  mengikuti `ttl_secs` titipan (plafon 7 hari), disapu di tick maintenance bersama `.tmp`
  yatim.
- **Endpoint** — `POST /mailbox/send {recipient,app,type,id,payload}` (fire-and-forget,
  konfirmasi lewat event `delivered` topic `mailbox:{app}:{id}`), `GET /mailbox/status`
  (jumlah titipan outbox + `inbox_pending`), `GET /mailbox/inbox?app=&limit=` (titipan yang
  sudah mendarat tapi belum diakui, **tertua dulu**), `POST /mailbox/ack {app,id}` atau
  `{items:[…]}` (buang dari inbox; **tidak** menyentuh `SeenSet`, jadi ack bukan pintu
  belakang untuk memutar ulang pesan lama). Event `delivered` di-emit **baik saat dial langsung
  sukses MAUPUN saat retry/proxy sukses** (`deliver_to_recipient`) — tapi hanya di node
  **pengirim asli** (`wire.sender == self`), bukan di proxy yang meneruskan titipan orang
  lain.
- **Frame yang dipancarkan** — `{type:"mailbox", app, msg_type, id, payload, sender}`.
  `sender` adalah **bukti, bukan klaim**: `verify_signature()` memverifikasi tanda tangan
  terhadap `wire.sender` sebagai public key, dan jalur proxy menolak
  `from != wire.sender`. Konsumen yang menggerbangi sesuatu berdasarkan siapa pengirimnya
  (mis. kiriman paket DChat: tawaran hanya sah dari pengirim yang tercatat di barisnya)
  **wajib** memakai field ini —
  nilai apa pun di dalam `payload` ditulis pengirim sendiri dan bisa diisi apa saja oleh
  kontak dikenal mana pun. Kernel tetap buta domain: ia tak tahu siapa memakainya untuk apa.
  Pengurasan `p2p:listen` meneruskan `sender` yang sama dari entri inbox durable — kalau
  tidak, gerbang berbasis pengirim akan menolak tepat kiriman yang mendarat saat tak ada
  pelanggan SSE, tanpa satu pun galat (dijaga `tests/Feature/Console/P2pListenDrainSenderTest.php`).
- **SDK** — `ctx.p2p.mailbox(app)` → `{ send(recipient,type,id,payload), on(cb) }`; `on`
  filter event SSE `mailbox` by `app` + parse payload.

## Kontrak semantik — at-least-once, bukan exactly-once

Delivery ini **at-least-once, bukan exactly-once**. Dedupe `(app,id)` **dipersist**
(`mailbox_seen.json`) jadi restart tak mereset seluruh dedupe (replay pesan lama tertutup
untuk entri yang masih tercatat), tapi tetap di-evict FIFO setelah `MAX_SEEN_ENTRIES` — proxy
relay yang menahan blob valid (masih dalam TTL, s/d 7 hari) masih bisa redeliver kalau entri
`(app,id)`-nya sudah ter-evict. `id` harus
unik per **event/state pesan**, bukan per entitas (mis. jangan pakai `id="order-1"` untuk
transisi "created" lalu "paid" pada order yang sama). Plugin (DMarket/DWallet/dst) wajib
idempoten terhadap payload berdasarkan `id`-nya sendiri di lapisan domain.

## Kenapa SSE saja tak pernah cukup (celah yang ditutup inbox)

`/events` adalah bus broadcast tanpa ingatan: pesan yang mendarat saat tak ada satu pun
pelanggan dipancarkan ke NOL pendengar dan lenyap. Sebelum ada inbox, `SeenSet` terlanjur
menandainya terlihat dan pengirim terlanjur diberi `ok:true`, jadi kiriman ulangnya ditolak
sebagai duplikat — janji "at-least-once sampai penerima" tetap ditepati, tapi ke **lapisan
aplikasi** delivery-nya at-most-once. Jendelanya bukan cuma boot (di `boot.rs` router ALPN
sengaja menyala sebelum listener HTTP): `php artisan p2p:listen` adalah **proses OS
terpisah**, jadi ia bisa belum tersambung berdetik-detik s/d bermenit-menit, dan
`BroadcastStream` yang `Lagged` membuang event — gap-nya diberitakan sebagai frame `lagged`
(lihat di bawah), bukan dibuang diam-diam. DChat selamat lewat dual-carry doc
CRDT; yang tidak punya dual-carry adalah order DMarket, bundle lisensi, dan listing search.

Pengurasnya `p2p:listen`, lewat **dua jalur yang keduanya wajib**:
1. **Pengurasan** — sebelum menyambung SSE, setiap kali reconnect, **dan setiap kali daemon
   mengirim frame `lagged`** (2026-08-16: pelanggan tertinggal, sejumlah event dibuang dari
   stream-nya — koneksinya masih hidup, jadi pengurasan yang menempel di reconnect tak akan
   terpicu dan itulah satu-satunya kesempatan), ia menarik
   `GET /mailbox/inbox`, memutar tiap entri lewat `P2pInboundEvent` (bentuk frame identik
   SSE), lalu meng-ack **satu per satu** (bukan sekali di akhir: pengurasan bisa menahan
   proses ini lama — `HandleAgentQuery` memanggil LLM — dan kalau ia mati di tengah, entri
   yang sudah diproses tak boleh ikut diputar ulang).
2. **Jalur SSE** — daemon menulis **setiap** titipan ke inbox, termasuk yang antarannya live
   dan mulus, jadi `handleFrame()` ikut meng-ack tiap frame `mailbox`. Tanpa ini inbox
   menumpuk sampai TTL 7 hari dan tiap reconnect memutar ulang seluruh backlog — bukan dobel
   yang tak berbahaya: `HandleAgentQuery` akan memanggil LLM lagi dan menjawab query berumur
   berhari-hari, dan transisi order DMarket didorong mundur ke state lama.

**Paket yang baru dipasang menuntut `p2p:listen` dimuat ulang.** Listener mailbox
didaftarkan di service provider paket, sementara proses `p2p:listen` sudah boot sebelum
paket itu ada — jadi frame untuk `app` miliknya diuras lalu di-ack tanpa ada yang
menanganinya, permanen dan tanpa satu pun galat. `PluginLifecycle::steps()` menutup ini
dengan langkah `optional` `php artisan p2p:listen-reload`, yang mencoba runner yang
tersedia di mesin itu (supervisor → launchd) dan diam saja kalau tak satu pun ada.

Dua batas yang perlu jujur dicatat: (a) ack dikirim sesudah `event()` tak melempar, tapi
hampir semua listener mailbox menelan galatnya sendiri — jadi "gagal diproses" umumnya tak
terlihat dan entrinya tetap diakui; retensi-saat-gagal butuh listener memberi sinyal gagal,
dan itu belum ada. (b) Pengurasan menarik **tanpa filter `app`**, jadi plugin browser-only
yang memakai `ctx.p2p.mailbox` akan melihat entrinya diakui `p2p:listen` sebelum tab-nya
pernah terbuka. Inbox ini memang jaring pengaman untuk lapisan PHP, persis tempat dual-carry
tak ada.
