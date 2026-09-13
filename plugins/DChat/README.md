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
- **Backend** — *tidak ada*. DChat murni konsumen `ctx.p2p` + API core `/api/p2p/*`
  (kontak, config, ICE). Riwayat dibaca langsung dari store CRDT daemon (`doc()`).
  Manifest ini hanya mendaftarkan app ke dock (slug `dchat`, ikon `message-circle`).

## Kontrak wire (WAJIB dipertahankan)

Dipakai bersama oleh peer lain di jaringan **dan** oleh offline-fold core
(`App\Listeners\DChatMessageMailboxListener`) — mengubahnya = memutus interop + korupsi riwayat:

- Mailbox app = **`dchat`** (lihat `service.js`).
- Doc key: `msg:{author}:{ts}` = `{text, replyTo, origin, file?, edited?}`,
  `react:{msgAuthor}:{msgTs}:{reactor}` = emoji, `receipt:{reader}:{msgAuthor}:{msgTs}` =
  `delivered|read`.
- Topic 1:1 = `sha256(pasangan endpoint_id terurut)`; grup = 32-byte acak.
- Sentinel undangan `dchat:invite:<base64>`, mention `@[endpoint_id]`, voice
  `dchat-voice-<ms>.webm`.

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
  otomatis juga tanpa tab browser (`DChatMessageMailboxListener` menarik saat fold), dan manual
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

**Rasio baca grup**: event `read` bawa `by` (endpoint_id pembaca); status naik ke **biru
HANYA kalau SEMUA anggota lain sudah baca** (jujur, bukan begitu satu orang buka), partial
tetap `delivered` + "Dibaca N/M" (bisa di-tap, daftar siapa sudah/belum). 1:1 = kasus khusus
grup dengan 1 pembaca.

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
  walau penerima offline (dititip proxy swarm sampai TTL). Grup tetap murni doc (mailbox 1:1).

Penerima **fold** payload mailbox → doc dengan key deterministik `msg:{author}:{ts}` yang SAMA
dengan jalur gossip → **idempoten** (put key sama = LWW no-op kalau echo gossip juga membawanya).
Fold terjadi di **dua tempat**: (1) FE (`service.js`, render instan saat app terbuka), dan (2)
**server-side** oleh core listener `App\Listeners\DChatMessageMailboxListener` via `p2p:listen`
(always-on plist) → pesan tetap **tersimpan ke riwayat walau tak ada tab browser** terbuka. Ini
yang menutup keluhan "kirim pesan gak sampai kalau app penerima tertutup". (Listener ini di
`app/Listeners/` inti, bukan backend plugin — DChat sendiri tetap tanpa backend paket.)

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

## Kartu beraksi dari paket lain

Percakapan boleh memuat **kartu** yang isinya milik paket LAIN — mis. tawaran instalasi
paket dari DNode, lengkap dengan tombol Pasang/Tolak. DChat tak pernah tahu apa isinya.

Yang mengalir di dalam pesan cuma pointer, sebagai sentinel teks
`dlabsos:card:{"kind":"dnode.package-offer","ref":"…"}`. Isi kartunya dibaca dari API paket
penyumbang di mesin masing-masing: nilai di doc CRDT ditulis peer, jadi ia klaim, bukan
bukti. Sentinel — bukan bentuk value baru — karena `DChatMessageMailboxListener` mem-fold
dengan dua cabang hard-coded: bentuk ketiga jadi teks kosong di jalur mailbox (jalur yang
dipakai saat tab tertutup) dan gelembung kosong di peer versi lama, dua-duanya tanpa galat.

Pendaftaran, validasi, dan gerbang lisensi penyumbang dipegang kernel
(`resources/js/kernel/desktop/cardLoader.js`, ADR-035). Tugas DChat cuma dua wadah:
`components/CardSlot.svelte` di dalam pesan dan `components/ThreadActions.svelte` di header
percakapan 1:1. Paket penyumbang menaruh kartu baru lewat `ctx.cards.send`, yang di sini
tersambung ke `chat.sendCard()` — ia mengirimnya sebagai pesan biasa, jadi paket itu tak
pernah menyentuh topic maupun doc milik percakapan ini.

Kartu undangan grup **tidak** dipindahkan ke mekanisme ini: sentinel `dchat:invite:` wajib
identik legacy demi interop wire, dan mengubahnya memutus peer versi lama tanpa galat yang
terlihat.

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

## Penyimpanan lokal

Key localStorage per-identitas: `dchatv2.known.*` (kontak aktif), `dchatv2.groups.*` (grup),
`dchatv2.flags.*` (hanya `muted`). Prefix `dchatv2.` **sengaja dipertahankan** walau slug sudah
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

Voice / video / screen-share **terverifikasi end-to-end** di VPS p2ptest: 2 peer nyata, ICE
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
npm run test:js     # unit test fungsi murni lib/ (runner bawaan Node, nol dependency)
npm run build       # build produksi — wajib bersih
php artisan octane:reload   # wajib sesudah build (kalau tidak halaman blank)
```

Uji end-to-end nyata (kirim/terima/receipt lintas peer) memakai harness multi-peer VPS atau dua
mesin LAN — chat = fungsional, boleh diverifikasi di browser.
