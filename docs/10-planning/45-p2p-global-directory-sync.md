# Planning: direktori kontak global + sinkronisasi swarm paralel

Perilaku kode yang berjalan hari ini ada di
[`../00-reference/50-workspace/70-p2p/`](../00-reference/50-workspace/70-p2p/README.md) —
itu naskah hidupnya (bootstrap direktori & maintenance di `20-contacts-directory.md`, pin
keep-alive & trust di `60-trust-resilience.md`). Dokumen ini menyisakan **batas yang masih
mengikat** dan **yang belum diputuskan**; nomor seksinya dipertahankan karena dirujuk dari
komentar kode (`pins.rs`, `tasks.rs`, `trust.rs`, `P2pService`, `client.js`) dan dari
dokumen reference di atas.

## 1. Online/offline ≠ connected/disconnected

Direktori presence hanya menandakan sebuah node **pernah heartbeat** dalam TTL — itu bukan
bukti node ini tersambung dengannya. "Connected" adalah fakta terpisah milik node lokal
(`onlinePeers`), dan keduanya tak boleh dipertukarkan di UI maupun di logika pengiriman.

**Sengaja TIDAK dikerjakan** (tak ada consumer, akan jadi over-engineering): UI
status-per-anggota-grup (panel/dot per member). `ThreadHeader` grup, `ComposeDialog` step
anggota, `Sidebar`/`PeerMap` semuanya cukup dengan signal global/count; breakdown per-topic
sudah tersedia di `chat.svelte.js` (`onlinePeersByTopic`) tapi tak dipakai secara visual.

## 2. Bootstrap direktori — batas yang dipilih sadar

- Bootstrap jalan **SEKALI per proses**, dipicu kondisi "`ContactStore` belum punya kontak
  peer sama sekali" — bukan loop, bukan tick berkala. Kalau candidate pool presence kosong
  saat itu, node diam sampai boot berikutnya.
- Sampling kandidat **paralel s.d. 10 sekaligus** (bukan pilih satu tercepat), dengan swap
  kandidat lambat (>3x median, di-`abort()` beneran) kalau masih ada sisa pool. Alasan user:
  kalau sisa <10 online, apa adanya — jaringan kecil tak butuh seleksi ketat.
- Presence KV **tidak pernah ditulis langsung ke `ContactStore`**. Ia cuma jembatan menemukan
  `endpoint_id`; data kontak asli selalu hasil connect + `ContactSyncProto`.
- **Gerbang CA komunitas untuk membatasi lingkup auto-sync belum ada.** Direktori memang
  didesain **global & publik** tanpa privacy-gating; room/grup privat via CA adalah fitur
  terpisah, bukan bagian direktori kontak. Fondasi CA-nya: [`../00-reference/50-workspace/70-p2p/20-contacts-directory.md`](../00-reference/50-workspace/70-p2p/20-contacts-directory.md).

## 2b. Existence ≠ koneksi aktif — jangan connect ke semua kontak

Prinsip yang harus dipegang (sama seperti mesh gossip/BitTorrent nyata — tak ada yang connect
ke semua peer sekaligus): direktori (exist) boleh besar dan murah, tapi **koneksi aktif harus
dibatasi** dan dipilih on-demand. Node yang tak sedang aktif dijangkau lewat propagasi mesh
atau dial on-demand (buka chat, kirim mailbox), bukan koneksi permanen ke semua orang.

Konsekuensi yang mengikat setiap perubahan `tasks.rs`: satu tick maintenance harus **selalu
selesai dalam waktu terbatas** berapa pun besar direktori — batasi target per tick, jangan
dial semua kandidat/kontak tiap tick.

**Pin ("auto-connect") = preferensi LOKAL node**, disimpan di `pinned_contacts.json`
(`pins.rs`), **bukan field CRDT** — "aku mau connect ke X" bukan fakta yang perlu disebar ke
`ContactStore` X lewat merge. Pin itu daftar kecil & bounded ("tim saya"), jadi koneksi
persisten wajar untuknya dan **tidak** untuk seluruh direktori. Istilah UI-nya "Auto-connect",
bukan "Pin"/"Sematkan" — kata itu sudah dipakai `Sidebar.svelte` untuk favorit-urutan
percakapan, konsep berbeda.

## 3. Existence vs trust — dua konsep terpisah, jangan dicampur

- **Existence ("kontak ada")** — hasil auto-sync direktori. Tidak butuh pembuktian fisik apa
  pun. Ini level "tahu kontak itu ada", bukan "percaya kontak itu".
- **Trust ("kontak dipercaya")** — konsep terpisah, naik derajat lewat bukti pertemuan fisik:
  sama-sama di LAN yang sama (mDNS neighbor), atau scan QR satu sama lain.
- **`trusted` BUKAN field CRDT.** Ia tinggal di store lokal `trusted_contacts.json`
  (`trust.rs`, pola identik `pins.rs`): penilaian SEPIHAK milik node ini, bukan fakta yang
  layak disebar via gossip. Kalau ia ikut full-merge Automerge, peer mana pun yang pernah
  sync bisa membroadcast klaim trusted untuk endpoint siapa pun dan menimpa nilai lokal tiap
  tick — celah struktural, bukan sekadar celah HTTP.
- **Klaim `trusted:true` di `POST /crdt/contacts` hanya diterima lewat dua jalur (OR):**
  `endpoint_id` ada di `node.lan_neighbors` (bukti mDNS real-time, self-pruning), ATAU
  `qr_nonce` valid & belum terpakai (challenge-response, TTL 2 menit, in-memory
  `node.qr_nonces`, one-time-use). Selain itu **`400`**, dan existence-nya pun tak ikut
  tertambah.
- QR/copy-paste **bukan** mekanisme join-network atau discovery kontak baru — perannya murni
  trust binding pada kontak yang sudah exist.

## 5. Belum diputuskan (di luar scope catatan ini)

- Bentuk gerbang CA cert untuk membatasi lingkup auto-sync direktori (grup/komunitas mana yang
  boleh saling sync).
- Apakah presence KV (murni cache heartbeat ber-TTL) cukup sebagai sumber bootstrap, atau
  butuh lapisan directory terpisah yang tidak volatile.
- Apakah QR scan boleh jadi jalur exist+trust **sekaligus** untuk kontak yang belum ada di
  direktori sama sekali — hari ini ia cuma menaikkan derajat kontak yang sudah exist.
- Mesh topology penuh ("si A terhubung ke si B" untuk pasangan yang tak melibatkan node
  lokal). Peer Map DChat hari ini cuma **star topology dari sudut pandang lokal** karena
  kernel tak expose topologi penuh; mesh penuh butuh mekanisme broadcast daftar koneksi baru
  di kernel — belum didesain.

Semua ini menunggu network tumbuh cukup besar untuk jadi masalah nyata, atau sampai user
eksplisit minta masuk mode plan untuk mendesainnya.
