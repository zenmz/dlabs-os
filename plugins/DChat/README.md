# DChat

Chat P2P antar DLabsOS — konsumen pertama **core communication** (`ctx.p2p`, lihat
[`docs/00-reference/50-workspace/70-p2p/`](../../docs/00-reference/50-workspace/70-p2p/README.md)
untuk positioning kernel, [`10-transport-api.md`](../../docs/00-reference/50-workspace/70-p2p/10-transport-api.md)
untuk referensi API). Tanpa server: pesan mengalir langsung peer-ke-peer (iroh), presence realtime.
Semua isi dokumen ini murni **perilaku plugin** di atas pipa generik `ctx.p2p` — daemon
sendiri tak tahu apa pun soal chat/reaksi/mention (lihat aturan "kernel buta-domain" di
dokumen kernel).

> **Sejarah**: plugin ini adalah hasil reboot arsitektur klien (dulu dirilis berdampingan
> sebagai `dchat-v2`). Plugin lama beserta god-store `store/chat.svelte.js` **dihapus
> 2026-08-06**; slug/nama kembali jadi `dchat`. Wire tak pernah berubah, jadi riwayat lama
> tetap terbaca dan peer versi lama tetap bisa saling chat.

## Isi paket

- **Frontend** `plugins/DChat/frontend/` — semua logika ada di sini: `App.svelte` (shell),
  `stores/` (domain), `lib/` (fungsi murni), `components/` (UI), `service.js` (jahitan p2p).
  `components/PeerMap.svelte` = window terpisah (`ctx.args.view === 'peer-map'`), visualisasi
  graph peer (`@xyflow/svelte` + `d3-force`), reuse kontak/`onlinePeers` yang sudah ada.
- **Backend** `plugins/DChat/` (PHP datar di akar, di-scan `PluginManager`) untuk dua hal:
  kiriman paket antar-node (lihat [§Kirim paket ke node lain](#kirim-paket-ke-node-lain)) dan
  **salinan daftar grup beserta kuncinya** (lihat [§Grup disimpan di node](#grup-disimpan-di-node)):
  `routes.php`, `Http/`, `Models/`, `Support/`, `Jobs/`, `Listeners/`, `Console/`,
  `database/migrations/`, `lang/`. **Isi percakapan tetap tanpa backend**: pesan, kontak, dan
  riwayat murni lewat `ctx.p2p` + API core `/api/p2p/*`, dibaca langsung dari store CRDT daemon
  (`doc()`) — tak ada satu pun tabel pesan di SQLite.

## Kontrak wire (WAJIB dipertahankan)

Dipakai bersama oleh peer lain di jaringan **dan** oleh offline-fold core
(`App\Listeners\MailboxMessageFoldListener`) — mengubahnya = memutus interop + korupsi riwayat:

- Mailbox app = **`dchat`** (lihat `service.js`).
- Doc key: `msg:{author}:{ts}` = `{text, replyTo, origin, file?, edited?}`,
  `react:{msgAuthor}:{msgTs}:{reactor}` = emoji, `receipt:{reader}:{msgAuthor}:{msgTs}` =
  `delivered|read`.
- Topic 1:1 = `sha256(pasangan endpoint_id terurut)`; grup = 32-byte acak.
- Sentinel undangan `dchat:invite:<base64>`, mention `@[endpoint_id]`, voice
  `dchat-voice-<ms>.webm`. `@semua` di grup tetap teks biasa (bukan token).
- Pesan sistem grup: value `msg:` membawa `sys: {type, members}` di samping `text` yang terbaca
  manusia. `type` = `create` | `add` | `remove` | `promote` | `demote`. Peer tanpa fitur ini
  menampilkannya sebagai pesan biasa.
- Undangan membawa `admins` (daftar `endpoint_id`). Undangan dari peer lama tanpa field ini =
  grup tanpa admin.

Fungsi wire-kritis (topic/sha256/mention/invite/media) ditutup unit test (`lib/__tests__/`,
jalankan `npm run test:js`).

## Arsitektur klien

Store fokus di `stores/` (runes), bukan satu god-store:

- `identity.svelte.js` — myId, nickname, delegate.
- `presence.svelte.js` — onlinePeers, pinLinks, auto-connect (keep-alive), `contactStatus`.
- `contacts.svelte.js` — direktori + known-list + topic 1:1 + surfacing inbound.
- `groups.svelte.js` — lifecycle grup + undangan.
- `conversations.svelte.js` — **mesin** thread/receipt/status/kirim/edit/reaksi/file/join
  (bagian paling sensitif).
- `view.svelte.js` — UI-ephemeral + orkestrasi (dialog/call/rekam/mention).
- `focus.svelte.js` — fokus window untuk read-receipt jujur.
- `index.js` — orchestrator (boot berurutan + wireEvents + teardown).
- `facade.js` — facade tipis `chat` (delegasi getter, **nol logika**) supaya komponen punya satu
  antarmuka domain stabil tanpa peduli batas store.

`lib/` = fungsi murni (crypto/topic/mentions/invites/media/groups/format/time/peerLayout/ringtone),
unit-testable. `components/` = satu folder seragam, semua styling via token `--dlabsos-*`
(`dchat.css` pakai prefix kelas `dcv-`).

## Fitur inti

- **Chat 1:1** — topic = `sha256(pasangan endpoint_id terurut)`; pesan via gossip, presence
  online/offline. Riwayat durable + sync antar-peer di store CRDT daemon (Automerge).
  **Auto-join semua conversation known saat boot** (`joinAllKnown()`, background non-blocking) —
  cukup DChat pernah dibuka sekali setelah kontak dikenal; dipanggil ulang tiap ada kontak/grup
  baru (`addContact`/`createGroup`/`acceptInvite`). Ditambah lapis kernel: daemon sendiri
  auto-resubscribe topic yang sudah punya riwayat di disk tiap kali **daemon** boot/restart
  (lihat [`70-p2p/30-doc-fabric.md`](../../docs/00-reference/50-workspace/70-p2p/30-doc-fabric.md)
  §Resubscribe otomatis) — pesan tetap masuk walau browser/plugin tak jalan sama sekali.
- **Kontak** — tambah peer dengan menukar **endpoint_id** (64-hex, "ticket"); tak ada direktori
  pusat berotoritas, tapi ADA direktori global desentralisasi (`ContactStore` CRDT, disebar
  lewat sync P2P antar peer — lihat
  [`70-p2p/20-contacts-directory.md`](../../docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md)
  bagian "Bootstrap direktori awal"). Salin ID sendiri dari sidebar untuk dibagikan. Dialog
  "Tambah Kontak" punya TIGA sumber: "Ditemukan di jaringan lokal" (mDNS, `lan.neighbors()`,
  otomatis **trusted**), pencarian "Cari handle online" (`presence.search()`, exact-match
  1 handle), dan "Cari di direktori global" (`contacts.search()`, server-side, banyak match) —
  semua ujungnya tetap panggil `addContact()` yang sama.
  - **Sidebar TIDAK dump seluruh `ContactStore`** (bisa ratusan-ribuan entri) — cuma kontak
    "aktif" (pernah ditambah/diajak chat via aksi eksplisit user) yang tampil, ditrack
    `knownContactIds` (localStorage per-identitas, `stores/contacts.svelte.js`). Kontak lain
    (hasil sync/gosip, belum pernah diinteraksi) cuma kelihatan lewat pencarian di dialog.
  - **Trust vs existence dipisah** — kontak hasil direktori global/gosip/presence-search/manual
    = *exist-only* (belum trusted), cuma jalur mDNS-neighbor yang otomatis menandai **trusted**
    (bukti fisik sama WiFi). QR-code belum diimplementasi.
- **Transfer file** — drag-drop / attach → `ctx.p2p.sendFile`; penerima dapat tautan unduh.
  **Kirim saat penerima offline**: daemon menyimpan byte lokal SEBELUM dial, jadi peer tak
  terjangkau membalas `{queued:true, id}` (bukan error) → pesannya tetap tercatat lewat
  dual-carry doc+mailbox. Byte menyusul: penerima menariknya dari pengirim (`svc.pullFile` →
  `POST /blobs/pull`) — otomatis saat pengirim kembali online (`onPresence` → `ensureBlob`),
  otomatis juga tanpa tab browser (`MailboxMessageFoldListener` menarik saat fold), dan manual
  lewat tombol "menunggu pengirim · coba lagi" di gelembungnya (file, media, maupun voice).
  `blobState` reaktif → byte tampil begitu tiba. **Pengirim tak lagi jadi satu-satunya sumber**:
  saat kirim ke peer offline, daemon juga menitipkan salinan TERENKRIPSI ke ≤3 kontak lain
  (`custody.rs`), dan penitip itulah yang mengantar begitu penerima muncul — file tetap sampai
  walau pengirim tak pernah online lagi. Penitip tak bisa membaca isinya **maupun nama
  filenya** (keduanya terenkripsi ECDH pengirim↔penerima) dan tak bisa menukarnya (sha256
  plaintext wajib == blob_id). Sisi browser
  tak berubah sama sekali: byte yang mendarat lewat penitip memancarkan SSE `file` yang bentuknya
  sama dgn jalur langsung. Kontrak & batasnya:
  `docs/00-reference/50-workspace/70-p2p/10-transport-api.md`.
- **Call & screen-share (beta)** — WebRTC di browser, signaling lewat core P2P, ICE dari
  `/api/p2p/ice`. Butuh **coturn** untuk jaringan symmetric NAT.
- **Peer Map** — tombol di sidebar (`view.openPeerMap()`) buka window baru berisi graph
  node-edge: "aku" di tengah + kontak di sekeliling, edge menyala kalau kontak ada di
  `onlinePeers` (status **connected**, bukan online/offline presence — lihat
  [`45-p2p-global-directory-sync.md`](../../docs/10-planning/45-p2p-global-directory-sync.md)
  §1). **Scope MVP: star topology dari sudut pandang lokal saja** — kernel belum expose
  topology penuh lintas semua peer (§5 dokumen yang sama).

## Balas/kutip & edit

Konten percakapan sungguhan (bukan side-channel), disimpan sebagai bagian value pesan itu
sendiri: `Msg{author,text,ts,reply_to_author?,reply_to_ts?}` (opsional mengutip pesan lain
via author+ts) dan edit menimpa `text` pesan yang sama (identitas pesan = `(author, ts)` asli,
`ts` bukan waktu edit). Catch-up sync membedakan pesan BENAR-BENAR baru dari pesan LAMA yang
berubah karena merge (emit `"edit"`, bukan duplikat `"message"`), termasuk saat edit terjadi
saat peer offline.

## Reaksi emoji

Satu reaksi per orang per pesan (key per-reactor: `{msg_author}:{msg_ts}:{reactor}` → emoji) —
react ulang = timpa, bukan tumpuk (meniru WhatsApp); cabut = tombstone, propagasi lewat merge
biasa. Ikut catch-up sync sama seperti balas/edit — reaksi yang dibuat saat penulis offline
tetap muncul begitu sync jalan.

**Status pesan grup mengikuti model WhatsApp**: centang dua abu-abu hanya kalau **semua**
anggota lain sudah menerima, biru hanya kalau semua sudah membaca. Pembaca dihitung sudah
menerima. Receipt `read` berlaku kumulatif ke pesan yang lebih tua. "N/M baca" di pesan sendiri
membuka **Info pesan**: Dibaca oleh, Terkirim ke, Belum menerima. Receipt dari orang yang sudah
keluar grup tidak ikut dihitung. 1:1 = kasus khusus grup dengan 1 anggota lain.

## Delivered/read receipt — jujur ala P2P

- **`delivered`** — OTOMATIS, dipicu begitu pesan orang lain baru diketahui (gossip real-time
  ATAU catch-up sync, termasuk pesan yang terkirim saat penerima offline lalu backfill). Bukti
  nyata pesan sudah ADA di device penerima, bukan tebakan dari status online.
- **`read`** — eksplisit, dipicu saat user **benar-benar melihat** percakapan (`markRead`).
  Best-effort — kalau penulis offline saat itu, diam (tak retry); satu receipt per (topic,
  penulis) dgn `ts` pesan terbaru, diterapkan kumulatif oleh sisi penulis.

**Fokus window — read-receipt digerbang dua lapis fokus** (bukan sekadar "topic terbuka"):
(1) fokus kernel (window DChat paling atas & terlihat, `windowFocused()`, memperhitungkan
sistem *space*), (2) fokus browser (tab visible & `document.hasFocus()`).
`windowActive = kernelFocused && browserFocused`; pesan yang datang saat blur/minimize tetap
**unread** (badge naik, receipt TIDAK dikirim) sampai user kembali fokus (`flushRead()`,
idempoten). Mencegah kebohongan "dibaca" saat user sebenarnya tak melihat — inti kejujuran P2P
dokumen ini. Default `kernelFocused=false` (under-report, bukan bocor).

## Keandalan pesan 1:1 — dual-carry (WS-A)

Pesan 1:1 dikirim lewat **DUA jalur sekaligus** supaya sampai walau penerima offline / app
tertutup — kernel tetap buta-domain, ini murni pola konsumsi plugin di atas pipa generik:

- **doc / CRDT** ([`doc()`](../../docs/00-reference/50-workspace/70-p2p/30-doc-fabric.md)) —
  jalur riwayat & sync antar-peer (key `msg:{author}:{ts}`), konvergen via catch-up sync.
- **mailbox** ([`mailbox()`](../../docs/00-reference/50-workspace/70-p2p/40-mailbox.md)) —
  **kurir keandalan** store-and-forward (`app=dchat`, id korelasi `{author}:{ts}`): sampai
  walau penerima offline (dititip proxy swarm sampai TTL). Grup memakai tipe `gmsg`, lihat
  [§Mailbox grup](#mailbox-grup).

Penerima **fold** payload mailbox → doc dengan key deterministik `msg:{author}:{ts}` yang SAMA
dengan jalur gossip → **idempoten** (put key sama = LWW no-op kalau echo gossip juga membawanya).
Fold terjadi di **dua tempat**: (1) FE (`service.js`, render instan saat app terbuka), dan (2)
**server-side** oleh core listener `App\Listeners\MailboxMessageFoldListener` via `p2p:listen`
(always-on plist) → pesan tetap **tersimpan ke riwayat walau tak ada tab browser** terbuka. Ini
yang menutup keluhan "kirim pesan gak sampai kalau app penerima tertutup". (Listener ini di
`app/Listeners/` inti, bukan backend paket: jalur pesan dibutuhkan setiap node, dan backend
paket DChat sengaja tak memuat semantik percakapan sama sekali.)

### Riwayat besar tidak dirender seluruhnya (2026-08-20)

Riwayat penuh **tetap di memori** — array beberapa ribu objek JS murah. Yang dibatasi hanya
yang masuk **DOM**: `lib/window.js` merender `WINDOW_STEP` (60) pesan terakhir, dan scroll ke
atas menambah satu langkah lagi sambil menjangkarkan posisi baca (`view.loadOlder`). Alasannya
terukur, bukan dikira: pada thread 2.000 pesan, SELURUH 2.006 gelembung masuk DOM dengan
`scrollHeight` 139.742 px untuk viewport 492 px, dan loop 20 langkah scroll tak selesai dalam
45 detik. Jendela ini sekaligus menutup biaya yang tak terlihat di angka DOM — `VoiceNote`
mendekode waveform di `onMount`, `MessageBubble` memicu tarikan blob per gelembung.

`crdtHistory()` tetap mengambil dan mem-fold SELURUH entri doc sekali per topic. Paginasi di
kernel TIDAK dilakukan karena `entries()` mengurutkan by key sedangkan `msg:{author}:{ts}`
terurut per-author dulu — "N terakhir menurut kunci" bukan "N terbaru menurut waktu".

### Hapus kontak/grup benar-benar menghapus riwayatnya (2026-08-20)

`removeContact`/`removeGroupLocal` memanggil `svc.forgetDoc(topic)` → `POST /docs/forget` di
kernel. Sebelum ini, keduanya cuma membuang kontak/grupnya; docnya tinggal, jadi reload
berikutnya membangun percakapannya kembali dari daftar doc — dengan `endpoint_id` hex mentah
karena aliasnya ikut terhapus. Penghapusannya **lokal**: peer lain tetap memegang salinannya,
dan pesan BARU dari mereka membangun percakapannya lagi (itu kontraknya, bukan regresi).
`conversations.afterRemove` ikut membersihkan set `joined` — kalau tidak, `ensureJoined` pulang
seketika saat kontak yang sama menyapa lagi dan percakapan barunya diam total tanpa error.

**Batasnya, dan teks dialognya menyebutkannya.** Penghapusan ini bertahan terhadap reload dan
restart daemon, **tidak** bertahan terhadap percakapan yang dilanjutkan: docnya CRDT dan lawan
bicara masih memegang salinan lengkapnya, jadi begitu topicnya di-join lagi, catch-up menariknya
kembali. Terukur di `--only=lupakan-topic`: sesudah disapa lagi, sisi yang menghapus berisi 5
pesan lama + 1 pesan baru. Dialognya karena itu **tidak** boleh berbunyi "tak bisa dibatalkan" —
itu mengulangi cacat yang sama, cuma ke arah sebaliknya.

Status pesan naik dari **ACK transport nyata** — event `delivered` mailbox (topic
`mailbox:dchat:{author}:{ts}`), di-emit saat dial langsung ATAU retry/proxy sukses — bukan
asumsi "peer online". Grup tak punya mailbox/ACK → tetap heuristik konektivitas.

**Chat 1:1 terenkripsi** (WS-E-P1): FE `setDocKey(topic, {peer})` saat buka percakapan, dan
listener server-side `setDocKey($topic, $author)` sebelum `docPut` — value doc di-enkripsi
ECDH sebelum broadcast gossip (lihat
[`30-doc-fabric.md`](../../docs/00-reference/50-workspace/70-p2p/30-doc-fabric.md)
§Enkripsi value).

**Chat grup terenkripsi**: grup punya `keyHex` acak 32-byte (`lib/groups.js::genGroupKey`),
didaftarkan `setDocKey(topic,{keyHex})` di cabang grup `ensureJoined`/`open`. Kunci disebar
**menumpang undangan** (`dchat:invite:` bawa `keyHex` — aman karena undangan itu pesan 1:1 yg
sudah terenkripsi ECDH). Grup lama tanpa keyHex tetap plaintext (backward-compat).
**Rotate-on-membership-change: JALAN sejak 2026-08-15.** Prasyarat yang dulu menahannya sudah
dibangun: kernel menyimpan **daftar** kunci per topik (terbaru dipakai mengenkripsi, semua
dicoba saat mendekripsi — `state.rs::topic_keys`, `doc.rs::dec_value`), dan FE menyimpan riwayat
kunci ber-epoch (`lib/groups.js::groupKeys`).

- **Mengeluarkan anggota** (`ThreadHeader` → ikon anggota → Keluarkan) memanggil
  `groups.removeMember()`: anggota dibuang, kunci dirotasi (epoch+1), kunci baru dikirim 1:1
  ber-sentinel **`dchat:groupkey:`** (`lib/groupkeys.js`) ke anggota **tersisa** saja.
- **Penerima** menolak kunci itu kecuali pengirimnya masih tercatat anggota grup DAN epoch-nya
  lebih tinggi — tanpa dua syarat itu kontak mana pun yang tahu topic bisa membajak grup.
- **Yang dibeli rotasi**: pesan SESUDAHNYA tak terbaca oleh yang dikeluarkan. **Yang tidak**:
  pesan yang sudah terlanjur ada di perangkatnya — itu tak bisa ditarik kembali, dan dialog
  konfirmasinya mengatakan itu apa adanya.
- **Anggota baru tetap bisa membaca riwayat**: undangan membawa SELURUH riwayat kunci (`keys`),
  pilihan sadar — tanpa itu ia tetap menerima doc lengkap tapi melihatnya sebagai `dlenc1:`.
  Kalau kelak riwayat memang ingin ditutup untuk anggota baru, kirim kunci terbaru saja DAN
  ajari UI menandai "pesan sebelum kamu bergabung" — jangan cuma yang pertama.
- Undangan dari peer versi lama (hanya `keyHex`, tanpa `keys`) tetap sah — diperlakukan epoch 0.
- **Batas riwayat kunci = 64, dan angkanya HARUS sama di dua tempat**: `lib/groups.js::MAX_KEYS`
  dan `daemons/p2p/src/state.rs::MAX_TOPIC_KEYS`. Kernel memegang kuncinya di memori dan
  memotong kelebihannya, jadi kunci yang disimpan FE melebihi batas kernel tak akan pernah bisa
  membuka apa pun — tersimpan di localStorage, hilang diam-diam saat dipakai. Dulu 16 vs 8, dan
  selisih itu membuat grup yang melewati rotasi ke-8 kehilangan pesan tertuanya untuk SEMUA
  anggota tanpa galat apa pun. Sekarang ada penjaganya:
  test JS membaca konstanta Rust langsung, jadi salah satu sisi tak bisa digeser sendirian.

Diuji hidup 3 peer: sesudah rotasi, dua yang tersisa
membaca pesan lama DAN baru; yang dikeluarkan tetap membaca yang lama, pesan baru terkunci.

## Mention, voice note, media

- **Mention `@`** — dikodekan di dalam TEKS pesan biasa sbg `@[<endpoint_id>]` (daemon
  perlakukan opaque, bukan field/protokol khusus). Klien parse token jadi `@Nama` (dari kontak
  lokal masing-masing) & deteksi "aku disebut" = teks memuat `@[myId]`. Murni konvensi teks —
  otomatis bertahan lintas reload/sync karena ikut teks pesan.
- **Pesan suara** — numpang jalur transfer blob (`sendFile`, direct-only); nama file
  `dchat-voice-<ms>.webm` = penanda + durasi (webm/opus MediaRecorder sering tak bawa durasi
  di metadata). Penerima deteksi prefix nama → render player (`VoiceNote.svelte`: waveform
  di-decode AudioContext, fallback bar rata). Pengirim simpan `localUrl` (blob:) untuk putar
  ulang punyanya sendiri (outgoing tak punya id daemon).
- **Gambar/video** — juga numpang jalur blob, dideteksi via ekstensi/mime (voice `.webm`
  dikecualikan), dirender thumbnail di bubble → tap buka **lightbox**
  (`MediaViewer.svelte`: swipe/panah antar media di percakapan, video autoplay+controls).

## Undang grup

Grup DChat = konstruksi FE lokal (localStorage, topic gossip acak) — anggota lain awalnya
tak tahu topic-nya. Undangan dikirim sbg pesan **1:1** ber-sentinel
`dchat:invite:<base64(JSON{topic,title,members,keyHex})>` ke tiap peserta (numpang jalur 1:1
yang sudah ada, tanpa protokol daemon baru; `keyHex` = kunci enkripsi grup). Penerima parse →
kartu Gabung → simpan grup dgn **topic dari pengundang** (bukan acak) + join topic itu. Karena
undangan = pesan 1:1 biasa, ia durable + ikut catch-up sync (sampai walau penerima offline saat
diundang). Pembuat auto-join topic grup saat membuat. Syarat: pengundang & penerima sudah saling
jadi kontak (tak perlu pernah chat sebelumnya) & DChat pernah dibuka sekali di sisi penerima
(`joinAllKnown()`, lihat §Chat 1:1).

**Tambah dan keluarkan anggota.** Anggota baru dikirimi undangan 1:1 biasa, lalu pesan sistem
`sys.add` ditulis ke doc grup. Mengeluarkan anggota menulis `sys.remove` lebih dulu (masih dengan
kunci lama, supaya yang dikeluarkan bisa membaca bahwa ia dikeluarkan), lalu merotasi kunci.

**Admin grup.** Grup baru menulis pesan pembuka `sys.create`, dan pembuatnya jadi admin pertama.
Daftar anggota dan admin **tidak disimpan sebagai kebenaran di tiap node**, tapi dihitung ulang dari
seluruh pesan sistem di doc grup (`foldMembership` di `lib/groupsys.js`): diurutkan menurut waktu,
lalu tiap pesan diperiksa apakah penulisnya admin saat itu. Doc CRDT konvergen, jadi semua node
mendapat hasil yang sama; daftar anggota di localStorage dan di node hanya cache.

- Hanya admin yang boleh menambah, mengeluarkan, menjadikan, atau mencabut admin. Pesan sistem
  dari bukan-admin dilewati.
- Rotasi kunci (`dchat:groupkey:`) hanya diterima dari admin. Undangan untuk grup yang sudah
  dikenal hanya dipakai kalau datang dari admin.
- Kalau tidak ada admin tersisa, anggota yang paling lama bergabung otomatis jadi admin.
- Node yang dikeluarkan menandai grupnya `inactive`: riwayat tetap terbaca, composer diganti
  pemberitahuan.
- **Grup lama** (tanpa `sys.create`) tetap mode terbuka: semua anggota boleh mengatur anggota, dan
  pesan sistem diterapkan satu per satu seperti sebelumnya. Jenis selain `add`/`remove` tidak
  mengubah anggota di mode ini.
- Batas: peer versi lama tidak mengenal admin. Kalau ia mengubah anggota di grup baru, peer versi
  baru melewatinya dan daftar anggota di peer lama jadi berbeda.

**Keluar, ganti nama, ganti foto.** Semua anggota boleh (`sys.leave`, `sys.rename {title}`,
`sys.avatar {image}`). Foto dipotong persegi 256×256 JPEG di browser (`lib/avatar.js`, maks.
64 KB) dan disimpan langsung di pesan sistem, bukan lewat blob, supaya sampai ke anggota yang
bukan kontak pengirim. Keluar grup ditulis dengan kunci yang masih berlaku, lalu node ditandai
`inactive`. Sesudah ada yang keluar, **hanya admin paling lama** yang merotasi kunci, supaya dua
admin tidak membuat kunci berbeda di epoch yang sama. Pemicunya pesan `leave` yang lebih baru dari
`keyRotatedAt` grup. Kalau admin itu offline, rotasi menunggu ia online; selama itu yang keluar
masih bisa membaca pesan baru. Grup lama (mode terbuka) tidak merotasi otomatis. "Hapus grup" di
daftar percakapan mengirim `sys.leave` dulu kalau kita masih anggota.

**File, foto, dan voice di grup.** Byte dikirim ke tiap anggota lewat jalur blob 1:1
(`sendFile`, maks. 3 paralel), jadi anggota offline dan titipan custody ditangani sama seperti
1:1. Metadata file dicatat sekali di doc grup. Id blob = sha256 isi file, jadi sama untuk semua
penerima.

## Kirim paket ke node lain

**Tawarkan paket terpasang ke node DLabsOS lain lewat percakapan, dan biarkan orang di sana
memutuskan tiap kiriman.** Ini satu-satunya bagian DChat yang punya backend.

Satu pemilik, beberapa node. Node core di Docker/VPS tak punya orang di depannya, dan
platform ini sengaja tanpa akun (ADR-001) — jadi "siapa boleh memasang paket di sini" tak
bisa dijawab dengan login. Yang tersedia adalah **akses ke node itu sendiri**: siapa yang
bisa membuka desktopnya boleh memutuskan apa yang terpasang di sana.

### Keputusan diambil per kiriman, bukan sekali untuk selamanya

Tak ada konsep "pengelola". Yang masuk lewat mailbox paling jauh melahirkan baris
`dchat_package_jobs` berstatus `offered`; yang menggerakkannya cuma tombol di kartu
percakapan mesin itu (ADR-025).

Kartunya menyebut apa yang akan terjadi — nama, versi, ukuran, dan **versi terpasang yang
akan ditimpa**. Menimpa paket terpasang bukan operasi yang sama dengan memasang baru: ia
mengganti kode yang mesin ini sudah percayai, jadi tombolnya berbunyi "Ganti" dan
konfirmasinya menuntut slug paket itu diketik.

Satu pengecualian, dan ia hanya bisa dinyalakan **dari mesin itu sendiri**:
`dchat_auto_senders`. Endpoint yang ada di sana kirimannya dipasang tanpa ditanya. Ada
karena node tanpa layar tak punya siapa pun untuk mengklik — dan node yang terkunci justru
yang paling butuh dikirimi paket perbaikan.

```bash
php artisan dchat:auto-accept              # daftar pengirim tepercaya
php artisan dchat:auto-accept {endpoint}   # nyalakan
php artisan dchat:auto-accept {endpoint} --remove
```

Plafon tawaran menganggur: **3 per pengirim, 20 total**, kedaluwarsa **7 hari**. Yang lewat
plafon maupun yang kedaluwarsa **dibalas alasannya**, bukan dibuang diam-diam — pengirim
yang tak dikabari menggantung di `offered` selamanya.

### Byte tak berpindah sebelum tawarannya diterima

Empat langkah, dan byte bergerak di langkah ketiga:

```
install-request (metadata + sha256)  →  install-accept  →  install-ready (byte sudah didorong)  →  install-result
```

Sampai diterima, zip menunggu di disk pengirim (`storage/app/dchat/offers/`). Ini bukan
kerapian: `POST /blobs` di daemon menulis salinan lokal **lalu** streaming ke peer, jadi
mendorong byte bersamaan dengan tawaran berarti 64 MB mendarat sebelum ada keputusan apa pun
— dan blob yang dipin kebal TTL maupun LRU (`daemons/p2p/src/blob_store.rs`).

Hash artefak baru didaftarkan ke `PinnedBlobRegistry` (`Support/PushedBlobs.php`) sesudah
byte benar-benar ada di blob store, yaitu state `sent`/`installing`. Pin dilepas begitu
kiriman berhenti bergerak; melepasnya tidak menghapus byte.

Plafon 64 MB **tanpa resume** — paket yang lebih besar ditolak di muka dengan angkanya
disebut.

### Protokol mailbox: satu app dengan percakapan

Seluruh definisinya di `Support/DChatMailbox.php`. Rust tak pernah tahu arti apa pun di sini
(ADR-201).

| `msg_type` | Arah | Efek di penerima |
|---|---|---|
| `install-request` | penawar → node | baris `dchat_package_jobs` berstatus `offered`; **tak** ada yang dipasang |
| `install-accept` | node → penawar | penawar mendorong byte, lalu mengabari `install-ready` |
| `install-decline` | node → penawar | kiriman ditandai `declined`, artefaknya dibuang dari disk |
| `install-ready` | penawar → node | hanya untuk kiriman yang SUDAH `accepted` di sini ⇒ antre `InstallPushedPackageJob` |
| `install-result` | node → penawar | keadaan job bergerak; pin blob dilepas saat tuntas |

`app` mailbox-nya **`dchat`**, sama dengan percakapan — yang memisahkan keduanya `msg_type`,
dan tiap listener menyaring miliknya sendiri (`Listeners/PackageTransferListener.php` vs
`App\Listeners\MailboxMessageFoldListener`).

`id` mailbox unik per **peristiwa**, bukan per entitas — semuanya disandarkan pada `job_id`
yang lahir baru tiap tawaran, sebab dedupe kernel `(app,id)` membuang peristiwa kedua tanpa
galat di kedua sisi kalau id-nya sama.

**`sender` frame adalah buktinya, bukan klaim.** `verify_signature` di kernel memverifikasi
tanda tangan terhadap `wire.sender` sebagai public key, dan jalur proxy menolak
`from != wire.sender`. Seluruh pencocokan di sini bersandar pada field itu — bukan pada nilai
di dalam payload, yang bisa diisi apa saja.

`install-ready` yang datang untuk kiriman yang belum diterima di mesin ini **diabaikan**;
tanpa itu ia jadi jalan pintas yang melewati keputusannya.

Peer yang belum diperbarui masih menaruh kirimannya di app terpisah `dnode` (nama paket yang
dulu memegang fitur ini). Frame itu **dibalas penolakan eksplisit** di app yang sama, bukan
didiamkan — yang diam membuatnya menunggu jawaban yang tak akan pernah datang.

### Prasyarat: kedua node sudah saling jadi kontak

Gerbang mailbox kernel adalah `ContactStore::is_known(wire.sender)` **di penerima**, dan
`POST /mailbox/send` menuntut `enc_pubkey` penerima sudah diketahui pengirim. Jadi
menawarkan paket hanya mungkin kalau **kedua** node sudah saling tercatat di direktori
kontak — praktisnya sudah terpenuhi kalau Anda bisa mengajaknya chat, karena jalur kontaknya
memang satu.

Gejala kalau belum: tawarannya tak pernah sampai — node tujuan menolaknya di kernel, sebelum
Laravel melihatnya. Periksa dengan `GET /crdt/contacts` di kedua daemon dan pastikan
`enc_pubkey` lawan **terisi**, bukan `null`. Konsekuensi praktis di harness Docker:
`docker compose down -v` membuang identitas node sekaligus direktori kontaknya.

### Pemasangan memakai jalur install yang sama

`InstallPushedPackageJob` → `PluginPackager::import()` → `RebuildAssetsJob`. Persis jalur
`plugin:install`/DSystem, jadi guard traversal/symlink, pengikatan folder-ke-slug, cek
`compat.min_kernel`, staging + rollback, dan seluruh perbaikan keamanan di sana otomatis
berlaku untuk paket yang datang dari node lain. **Tidak ada jalur install kedua.**

Job, bukan inline di listener: listener hidup di dalam koneksi SSE `p2p:listen`, dan satu
tarikan blob bisa 30 detik per operasi baca — menahannya menunda SEMUA frame mailbox lain,
termasuk pesan percakapan itu sendiri.

Yang ditolak, dan kenapa:

- **Menimpa paket `"protected": true`** — dibaca dari manifest **terpasang**, bukan dari
  manifest di dalam zip: flag di zip dikuasai pengirim, jadi kiriman ber-slug `dchat` yang
  menghilangkan flag itu akan lolos cek yang membaca dirinya sendiri.
- **`slug` manifest ≠ yang dikabarkan** — kabar dan byte harus menyebut hal yang sama.
- **sha256 tak cocok** — diperiksa ulang tepat sebelum zip dibuka, walau kernel sudah
  memverifikasinya saat menyimpan: jeda antara "tersimpan" dan "dibuka" adalah jendela di
  mana berkas bisa berubah, dan biayanya cuma satu hash.
- **Paket ber-daemon di node tanpa runner** — akan terpasang mulus dan daemonnya tak pernah
  menyala; "berhasil" yang tak ada artinya.
- **Paket ber-frontend di node tanpa npm** — bundle-nya tak akan pernah terbentuk dan
  window-nya terbuka kosong.

Dua yang terakhir diperiksa **di penerima**, bukan di penawar: sesudah izin tahan lama
dicabut, penawar tak lagi punya data terpercaya tentang mesin tujuan.

### Kemampuan node dilaporkan, bukan ditebak

`Support/NodeCapabilities.php`: `kernel_version`, `frontend_build` (ada `npm`),
`daemon_runner` (`Runner::terpasang()` atau ada `launchctl`), `os`. Dibacakan lewat
`GET /self` dan dipakai penerima untuk menolak paket yang tak akan berfungsi di sana.

### Endpoint

Prefix `api/plugins/dchat` (penjaga asal inti `browser.origin`, ADR-125; tak ada route-model
binding, jadi `SubstituteBindings` tak dipasang).

| Method | Path | Guna |
|---|---|---|
| GET | `/self` | endpoint id mesin ini + kemampuannya |
| GET | `/packages` | paket terpasang + apakah bisa ditawarkan |
| POST | `/offers` | tawarkan satu paket ke satu node (**belum** mengirim byte) |
| GET | `/jobs` | 50 kiriman terakhir; `?direction=` & `?peer=` |
| GET | `/jobs/{jobId}` | satu kiriman — sumber isi kartu |
| POST | `/jobs/{jobId}/accept` | terima tawaran masuk |
| POST | `/jobs/{jobId}/decline` | tolak tawaran masuk |
| GET | `/auto-senders` | pengirim yang kirimannya dipasang tanpa ditanya |
| POST | `/auto-senders` | nyalakan untuk satu endpoint |
| DELETE | `/auto-senders/{endpointId}` | cabut |

Galat memakai kontrak `{message,key,params}` (`App\Support\ApiMessage`, ADR-029);
katalognya `lang/{en,id}/errors.php`, dicerminkan ke `frontend/lang/*.json` supaya klien bisa
menerjemahkan ulang kalau locale-nya beda dari locale server.

### Kartunya UI DChat sendiri

`components/PackageOfferCard.svelte` (di dalam pesan, dirender `MessageBubble.svelte`),
`components/SendPackageButton.svelte` (header percakapan 1:1), dan
`components/PackagePickerDialog.svelte` (dialog pemilih paket).

Yang mengalir di dalam pesan cuma **pointer**, sebagai sentinel teks
`dlabsos:card:{"kind":"dchat.package-offer","ref":"…"}` (`frontend/lib/card.js`). Isi kartunya
dibaca dari `GET /jobs/{ref}` di mesin masing-masing: nilai di doc CRDT ditulis peer, jadi ia
klaim, bukan bukti. Sentinel — bukan bentuk value baru di doc — karena
`MailboxMessageFoldListener` mem-fold dengan dua cabang: bentuk ketiga jadi teks kosong di
jalur mailbox (jalur yang dipakai saat tab tertutup) dan gelembung kosong di peer versi lama,
dua-duanya tanpa galat.

Prefiks `dnode.package-offer` tetap dikenali parser-nya: tawaran yang sudah tersimpan di
transkrip sebelum fitur ini pindah memakai nama paket lamanya.

### Batas yang berlaku

- **Tak ada jaminan waktu.** Mailbox at-least-once; node yang mati menerima kirimannya saat
  hidup lagi.
- **Penawar harus online saat tawarannya diterima.** Byte baru didorong pada saat itu.
- **Pemasangan menuntut rebuild aset di node tujuan.** `RebuildAssetsJob` memanggil
  `npm run build` + `octane:reload` di sana; window paket baru muncul sesudah halaman dimuat
  ulang.
- **Alasan kegagalan menyeberang sebagai teks, bukan sebagai kunci.** `install-result`
  membawa `reason` yang sudah diterjemahkan di node yang memproduksinya — jadi ia memakai
  locale node itu, bukan locale layar yang membacanya.
- **Kegagalan pemrosesan tak menahan ack.** `p2p:listen` meng-ack sesudah `event()` tak
  melempar, dan listener ini menelan galatnya sendiri supaya satu frame rusak tak menjatuhkan
  koneksi SSE — jadi keadaan sebenarnya tinggal di `dchat_package_jobs`, bukan di inbox
  daemon.

Kartu undangan grup **tidak** memakai mekanisme ini: sentinel `dchat:invite:` wajib identik
legacy demi interop wire, dan mengubahnya memutus peer versi lama tanpa galat yang terlihat.

## Kartu dari paket lain

Kartu apa pun selain tawaran paket dirender lewat registry kartu kernel
(`@dlabsos/kernel/lib/cardRegistry.js`, ADR-123), jadi paket baru tak pernah menyentuh DChat.
Paket pemilik mendeklarasikan kind-nya di `frontend/cards.js` miliknya sendiri; kontraknya di
[`00-desktop-kernel.md`](../../docs/00-reference/50-workspace/00-desktop-kernel.md#registry-kartu-chat-frontendcardsjs).

- `lib/card.js` `parseCard` menerima `dchat.package-offer`, `dnode.package-offer`, atau kind
  berbentuk `/^[a-z0-9-]{1,64}\.[a-z0-9-]{1,64}$/`, tanpa melihat registry. Aturan `ref`
  (`/^[A-Za-z0-9_:-]{1,120}$/`) tidak berubah, karena peer lama menolak kartu yang melanggarnya.
- `MessageBubble.svelte`: kedua kind tawaran paket tetap ke `PackageOfferCard`; kind lain ke
  `components/RegisteredCard.svelte`, yang menunggu `ready()` registry, me-`resolve(kind)`,
  memeriksa gerbang lisensi paket pemilik, memuat katalog pemilik dan komponennya, lalu
  me-mount-nya di dalam `<svelte:boundary>` dengan `{kind, ref, peer, t, apiBase}` milik paket
  pemilik. Stubnya: "Kartu dari paket {slug} (tak terpasang)" bila kind tak ter-resolve (paket
  tak ada di daftar `/api/plugins`, termasuk paket `headless`), "(butuh lisensi)" dengan tombol
  "Buka {slug}" bila `license.status()` pemilik belum mengizinkan (kartu tak pernah memulai masa
  coba; window pemilik yang melakukannya), dan "gagal dimuat" bila komponennya tak ada atau
  melempar.
- `peer` = penulis pesan **menurut klaim** doc CRDT, bukan identitas terverifikasi; renderer
  tidak boleh memakainya untuk otorisasi.
- Pratinjau di daftar percakapan memakai label kind dari katalog pemilik; bila belum bisa,
  "Kartu {slug}". Registry dan katalog pemilik dimuat di latar sesudah boot (boot dan panggilan
  masuk tak menunggunya), lalu pratinjau yang berupa kartu diperbarui.
- Peer DChat lama melihat kartu baru sebagai teks sentinel mentah, tanpa galat.

### Bagikan kartu dari paket lain (`ctx.args.share`)

Paket lain meminta DChat mengirim satu kartu dengan membuka window DChat baru:

```js
ctx.openWindow({
    pluginSlug: 'dchat',
    instanceKey: 'share:' + nonce,
    title: 'Bagikan ke chat',
    args: { share: { kind, ref, nonce } },
});
```

- `kind` dan `ref` wajib lolos aturan `parseCard` di atas; `nonce` = hex acak per klik
  (16–64 karakter hex; DSpec memakai 16 byte). Permintaan yang tak lolos menampilkan
  "Permintaan bagikan ini tidak valid".
- **Mode share ditentukan `instanceKey`, bukan args.** Hanya window ber-`instanceKey` berawalan
  `share:` yang menjadi window share; pakai `'share:' + nonce` supaya tiap klik melahirkan window
  baru. Window share yang sedang terbuka mengganti permintaannya bila menerima args baru lewat
  `ctx.window.onArgs`. Window DChat lain (utama, peta peer) yang menerima `args.share` — lewat
  `onArgs` atau dari layout tersimpan — tidak berubah jadi window share dan tetap menjawab
  panggilan. Ia membuang `share` dari args-nya sendiri lewat `ctx.window.setArgs()`. Hanya
  permintaan yang datang lewat `onArgs` (terjadi di satu tab saja) yang dibukakan window
  `share:{nonce}`; permintaan yang terbawa layout tersimpan cuma dibuang, karena setiap tab me-mount
  record itu dan akan membuka window share ganda.
- Window share adalah tampilan ringan: boot-nya hanya identitas dan daftar kontak/known (baca
  saja, tanpa menulis localStorage, tanpa join semua percakapan, tanpa `surfaceOfflineDocs`), ia
  hanya mendaftar percakapan **direct** yang sudah ada (`sendCard` butuh topic 1:1) dan hanya
  me-join percakapan yang dipilih, tidak berlangganan sinyal call, tidak mengambil offer panggilan
  yang tertunda, tidak menandai apa pun dibaca, dan tidak memasang event daemon.
- **Hanya window utama yang menjawab panggilan.** Window share dan peta peer tidak memasang
  listener call, dan notifier panggilan kernel (`kernel/lib/callWindow.js`) hanya menghitung window
  utama, jadi offer yang datang saat hanya window lain yang terbuka tetap membuka window utama.
- Sesudah `sendCard` berhasil, nonce dicatat di localStorage (`dchatv2.shared`, 200 terakhir),
  lalu window menutup dirinya lewat `ctx.window.close()` dengan toast "Terkirim ke {nama}".
  Mount dengan nonce yang sudah tercatat (mis. muat ulang sebelum window tertutup) tidak
  mengirim ulang: ia menampilkan "Sudah dibagikan" dan menutup diri.
- Window DChat bisa hidup bersamaan (utama, share, peta peer): `main.js` menyimpan instance per
  container dan kernel 1.5.0 menyerahkan container ke `unmount`, jadi menutup satu window tidak
  membongkar window lain.

## Call, screen-share & PiP

Media (call/screen/voice) = **WebRTC di browser** (`RTCPeerConnection`, `getDisplayMedia`/
`getUserMedia`); signaling dititip lewat ALPN signal core, ICE dari `/api/p2p/ice`. iroh tak
menyentuh byte media. Kontrak signaling (event `signal`, field `data.t`): `offer{sdp,kind}`
(kind `camera`|`screen`|`voice`) · `answer{sdp}` · `ice{candidate}` · `reject` · `bye`.
`CallPanel.svelte` = state machine `incoming`→terima→`connecting`→`active` (+`ringing` sisi
caller): panggilan masuk **tak auto-jawab**, kontrol mute/kamera, durasi + deteksi kualitas
direct/relay (`getStats`), timeout tak-dijawab/gagal-menghubungkan/putus-tak-pulih → state
gagal (bukan menggantung diam). Tiga jenis dari `ThreadHeader` (chat 1:1): **panggilan suara**
(ikon `phone`, audio-only), **video** (`video`), **berbagi layar** (`monitor-up`, satu arah).

- **Secure-context guard (WAJIB)** — `getUserMedia`/`getDisplayMedia` hanya ada di **secure
  context** (HTTPS atau `localhost`/`127.0.0.1`). Di `http://IP:port` biasa `navigator.mediaDevices`
  === `undefined` → dulu call gagal senyap dgn TypeError. `lib/media.js::callSupportReason(kind)`
  dipakai `ThreadHeader` men-disable tombol + tooltip ("Panggilan butuh koneksi aman…") saat tak
  didukung, dan `CallPanel.getLocalMedia`/`mediaErr` melempar pesan jelas (bukan TypeError mentah).
  Untuk akses REMOTE (browser di mesin lain), pakai HTTPS satu-origin (lihat di bawah) atau tunnel
  ke `http://localhost`.
- **Panggilan suara (voice, audio-only)** — `kind='voice'` → `getUserMedia({audio:true,video:false})`.
  UI panggung avatar (tanpa video), sink audio remote lewat elemen video ter-`hidden` (audio tetap
  main saat display:none), kontrol mic + durasi + kualitas (tanpa tombol kamera). PiP mengambang
  menampilkan **avatar** (bukan video kosong).
- **Ringtone (`lib/ringtone.js`)** — disintesis WebAudio (tanpa aset biner): *ringback* sisi
  pemanggil saat `ringing`, *nada masuk* sisi penerima saat `incoming`; berhenti otomatis di
  `active`/`ended`/`failed`/unmount. Best-effort — degrade senyap kalau autoplay policy memblok.
- **Panggilan masuk saat window DChat TERTUTUP** — listener call di `App.svelte`
  (`svc.on('signal', onCallSignal)`) mati saat window ditutup → offer hilang. Notifier
  kernel-level `resources/js/kernel/desktop/p2pCallNotify.js` (`initP2pCallNotify`, di-wire di
  `desktop/main.js` seperti `p2pNotify`) dengar `signal` lepas dari window: kalau window DChat
  ada (cek `windowStore`) → plugin yang urus (no-op); kalau tertutup → Notification OS +
  simpan offer PENDING (TTL 30s = `RING_TIMEOUT_MS`), klik → `openWindow({pluginSlug:'dchat'})`;
  `App.svelte` men-drain offer (`takePendingCallOffer`) saat mount → `onCallSignal` menyambung.
  Batas: signaling WebRTC butuh kedua peer online (wajar utk call live); ICE yg tiba sebelum
  window mount bisa terlewat (sama seperti perilaku saat window blur).
- **PiP mengambang saat window blur (call aktif)** — `CallPanel` expose `onRemoteStream`,
  `stores/view.svelte.js` pegang `remoteStream` + `windowInactive`, tampilkan `PipCall.svelte`
  lewat primitif kernel `ctx.ui.pip` saat call aktif & window tak fokus. Video PiP **sengaja
  di-mute** (audio tetap dari `CallPanel` yang masih mounted, cegah dobel). ✕ chrome cuma
  **menyembunyikan** (bukan mengakhiri call); hang-up beneran ada di tombol `PipCall.svelte`.
  Batasan: PiP yang disembunyikan manual tak bisa dipanggil ulang selain lewat siklus
  fokus→blur lagi.
- **Incoming-call toast saat window blur** — kalau tak fokus, `ctx.ui.toast()` dgn tombol aksi
  "Buka" (dedup → fokus window yang sudah terbuka). Sticky 30 detik (selaras
  `RING_TIMEOUT_MS`), ditutup lebih awal begitu call tersambung/window difokus/call berakhir.

## Trust model chat (spesifik plugin ini)

Pesan **tidak ditandatangani** (keputusan sejak awal, beda dari `mailbox`/`feed` kernel yang
wajib sig ed25519). Field `author` self-asserted & tak diikat ke identitas koneksi — peer sah
di satu topic secara teoretis masih bisa mengirim pesan ber-`author` palsu. Diterima karena
single-user + kontak = orang yang kamu pilih sendiri. Nama kontak juga self-asserted (broadcast
`nickname` oleh pemiliknya sendiri, terikat sig; override lokal `local_name` privat) —
identitas sesungguhnya tetap diverifikasi lewat handshake kriptografis iroh saat connect,
mDNS/presence cache cuma bantu *menemukan* kandidat.

## Mailbox grup

Pesan grup tetap ditulis ke doc grup, tapi salinannya juga dititip lewat mailbox (`app=dchat`,
tipe **`gmsg`**, id `{author}:{ts}`) supaya sampai walau pengirim dan penerima tidak pernah online
bersamaan.

- **Pengirim** (`carryGroup` di `stores/conversations.svelte.js`) mengirim salinan hanya ke anggota
  yang tidak terlihat terhubung di topic itu. 30 detik kemudian, anggota yang belum menulis receipt
  `delivered`/`read` juga dikirimi salinan. Pesan sistem dikirim sekali tanpa pengecekan ulang
  (tidak punya receipt), dan `sys.remove` ikut dikirim ke anggota yang dikeluarkan.
- **Penerima** melipatnya **di server**, bukan di browser: `Listeners/GroupMailboxFoldListener.php`.
  Hanya frame server yang membawa `sender` dari kernel, jadi hanya di sana bisa dicek bahwa
  pengirim = penulis pesan dan pengirim anggota grup (menurut `dchat_groups`). Browser menerima
  hasilnya lewat event `change` doc biasa.
- Sebelum menulis, listener mendaftarkan **seluruh** riwayat kunci grup ke daemon, dari yang paling
  lama ke yang paling baru (`P2pService::setDocKeyHex`). Kernel mengenkripsi dengan kunci yang
  terakhir didaftarkan, dan mendaftarkan ulang kunci lama memindahkannya ke depan. Kalau
  pendaftaran gagal, pesan tidak ditulis, supaya tidak ada value plaintext di doc grup.
- Tipe sengaja bukan `msg`: listener inti `MailboxMessageFoldListener` melipat `msg` sebagai 1:1 dan
  memanggil `setDocKey(topic, peer)`, yang akan menaruh kunci ECDH 1:1 di depan kunci grup.
- Batas: grup yang belum dikenal server (undangan belum diterima, atau anggota baru yang belum
  tercatat) diabaikan; pesannya tetap sampai lewat sync doc. Kalau salinan kunci di server
  tertinggal dari browser (rotasi yang belum terkirim ke `/groups`), pesan hasil lipatan
  terenkripsi dengan kunci lama yang masih dipegang semua anggota, termasuk yang sudah
  dikeluarkan.

## Grup disimpan di node

Kunci grup acak dan hanya dibagikan lewat undangan, jadi tidak bisa dihitung ulang seperti kunci
1:1 (ECDH dari identitas). Kalau kuncinya cuma ada di localStorage, data browser yang terhapus
membuat riwayat grup tidak terbaca lagi. Karena itu daftar grup disalin ke node:

- Tabel `dchat_groups` (model `ChatGroup`), satu baris per `(owner_endpoint_id, topic)`. Kolom
  `keys` memakai cast `encrypted:array`, jadi kunci tidak tersimpan polos di SQLite. Pemiliknya
  identitas daemon (`P2pService::endpointId()`); daemon mati = `503`.
- Endpoint: `GET /api/plugins/dchat/groups`, `PUT /groups/{topic}`, `DELETE /groups/{topic}`.
  `PUT` selalu **menggabungkan** riwayat kunci (dibatasi 64, sama dengan `MAX_TOPIC_KEYS`). Nama dan
  anggota hanya ditimpa kalau `updatedAt` kiriman tidak lebih lama dari yang tersimpan.
- localStorage tetap jadi cache dan tetap dibaca lebih dulu supaya sidebar langsung terisi.
  `saveGroups` memberi cap `updatedAt` pada grup yang berubah lalu memberi tahu store; store
  mengantrekan perubahannya di `dchatv2.groupsync.*` dan mengirimnya ke node. Antrean yang gagal
  terkirim dicoba lagi di perubahan atau boot berikutnya.
- Saat boot, store menggabungkan salinan node dengan localStorage (`lib/groupsync.js`): kunci
  selalu digabung, sisanya mengikuti salinan yang paling baru diubah. Grup yang hanya ada di node
  muncul lagi dan langsung di-join. Grup yang hanya ada di browser di-upload — ini juga jalur
  migrasi grup lama.
- Batas: grup tetap per node. Pindah ke node lain tetap butuh undangan ulang. Grup yang dihapus
  di satu browser bisa muncul lagi kalau browser lain di node yang sama masih menyimpannya di
  localStorage dan belum tahu soal penghapusan itu. Kalau `APP_KEY` diganti, kolom kunci tidak
  bisa dibuka lagi.

## Penyimpanan lokal

Key localStorage per-identitas: `dchatv2.known.*` (kontak aktif), `dchatv2.groups.*` (grup, cache dari salinan node), `dchatv2.groupsync.*` (antrean grup yang belum terkirim ke node),
`dchatv2.flags.*` (hanya `muted`), dan `dchatv2.shared` (nonce kartu yang sudah dibagikan, tidak per identitas). Prefix `dchatv2.` **sengaja dipertahankan** walau slug sudah
kembali jadi `dchat` — key `dchat.*` masih berisi state plugin lama (bentuk berbeda:
arsip/favorit/starred) dan dibaca sekali sebagai **seed** saat namespace ini kosong. Percakapan
1:1 yang sudah ada juga otomatis ter-surface dari CRDT doc daemon lewat `surfaceOfflineDocs()`
walau known-list kosong.

## Infra media (akses remote & symmetric NAT)

- **HTTPS satu-origin (secure context untuk akses remote)** — reverse proxy **Caddy**
  (`.deploy/docker/Caddyfile`, program supervisor `caddy` via binary `frankenphp`) mem-proxy
  app + p2pd (`/__p2pd`) + metricsd (`/__metricsd`) di bawah satu origin TLS `:5443` → hilangkan
  mixed-content **dan** CORS. Opt-in lewat overlay `docker-compose.https.yml` (map port + set
  daemon base RELATIF). Cert = CA internal Caddy (self-signed, ber-SAN `PUBLIC_HOST`) → percayai
  root Caddy / terima sekali. Alternatif uji cepat: tunnel port peer ke `http://localhost`.
- **TURN (coturn) untuk symmetric NAT/CGNAT** — STUN saja tak cukup di symmetric NAT.
  `P2pService::iceServers()` menambah entri TURN **time-limited** (skema REST coturn
  `use-auth-secret`: `username="<expiry>:<label>"`, `credential=base64(HMAC-SHA1(secret,username))`)
  bila `P2P_TURN_URLS` + `P2P_TURN_SECRET` di-set (opt-in per deploy). Shared-secret tak pernah
  bocor ke browser. Lihat `config/p2p.php` (`turn`).

## Yang TIDAK ada (sengaja)

Arsip percakapan · favorit/sematkan percakapan (beda dari **auto-connect pin** yang
DIPERTAHANKAN) · pesan tersimpan (starred) · ekspor riwayat · pengaturan "Tampilan" (tema
diatur desktop) · pengaturan "Penyimpanan & Data". `SettingsDialog` = 5 seksi
(**Profil · Akun · Privasi · Notifikasi · Tentang**); chip filter sidebar = **Semua · Belum
dibaca · Grup**; flag percakapan yang tersisa hanya `muted`.

## Status uji

Voice / video / screen-share **terverifikasi end-to-end** di VPS kemenpora-dev: 2 peer nyata, ICE
`direct`, siklus ring→terima→tersambung→durasi→hangup bersih. Badge "Beta" masih tampil
di `CallPanel` (relay/TURN & lintas-jaringan luas belum diuji lebar).

## Belum

Cut-over live daemon produksi (`php artisan daemon:sync --slug=p2p`) masih dijalankan manual
oleh user. HTTPS Caddy by-IP belum diverifikasi di browser (friksi cert self-signed) — config
standar, di-uji via `curl -k`.

Rotate-on-membership-change kunci grup **sudah selesai**: daftar kunci per topik (batas 64,
sinkron dgn `MAX_TOPIC_KEYS` di kernel), sentinel `dchat:groupkey:` ber-epoch, dan penolakan
kunci dari non-anggota/epoch mundur — ketiganya terverifikasi di uji multi-peer.

## Verifikasi

```bash
php artisan test plugins/DChat/Tests   # backend kiriman paket
npm run test:js     # unit test fungsi murni lib/ (runner bawaan Node, nol dependency)
npm run build       # build produksi — wajib bersih
php artisan octane:reload   # wajib sesudah build (kalau tidak halaman blank)
```

Uji end-to-end nyata (kirim/terima/receipt lintas peer) memakai harness multi-peer VPS atau dua
mesin LAN — chat = fungsional, boleh diverifikasi di browser.
