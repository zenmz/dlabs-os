# Colekan Sentinel — Perambatan untuk Muatan yang Tak Muat di Frame Gossip

> Index folder: [`README.md`](README.md). Batas frame & jalur cadangannya:
> [`10-transport-api.md`](10-transport-api.md) §Batas frame gossip 4096.

Modul `daemons/p2p/src/sentinel.rs` (+ `fabric::handle_sentinel`/`broadcast_sentinel`).

## Masalah yang diselesaikan

Muatan ≥ `GOSSIP_PAYLOAD_LIMIT` tak bisa disiarkan: `write_frame` menolaknya dan error
tulisnya memutus koneksi ke tetangga untuk **semua** topic. Jalur cadangannya adalah
**dorongan terarah** lewat ALPN ke `online_peers ∪ topic_members`, di-cap 8.

Itu menghentikan kerusakannya, tapi tidak merambat. Di swarm yang lebih besar dari derajat
tetangga plumtree, anggota yang tak dikenal penulis baru menyusul saat `NeighborUp`
berikutnya — dan untuk topic yang keanggotaannya cuma dikenal sebagian oleh tiap node, itu
bisa lama. Terukur pada rantai 8 peer (tiap peer hanya kenal pendahulunya): muatan 8 KB
hanya sampai ke 6 dari 7 penerima.

## Bentuknya

Pisahkan **pemberitahuan** dari **muatan**. Yang merambat lewat gossip cuma ~190 byte:

```
DLSENT1\n{"v":1,"m":"doc","t":"<topic>","f":"<endpoint_id penulis>","g":"<16 hex>","ts":…}
```

- `f` = **penulis**, bukan pengantar. `msg.delivered_from` cuma tetangga plumtree yang
  meneruskan; menariknya dari sana akan salah sasaran.
- `g` = penanda generasi — sidik jari snapshot (doc) atau `event_id` (feed). Salinan kembar
  yang datang lewat beberapa tetangga dijatuhkan **tanpa dial sama sekali**.
- `m`/`t` divalidasi terhadap mode & topic reader lokal; `ts` di luar ±60 detik dibuang.

Penerima menariknya sendiri lewat merge-sync/feed-sync yang sudah ada. Jalur tarik ini
membalik arah request/response, jadi kelas cacat "`finish()` bukan berarti diterima" yang
menghantui dorongan push tidak berlaku di sini.

## Kenapa ALPN tetap `/0` (tak naik versi)

Peer versi lama menerima sentinel dan mencoba memprosesnya sebagai muatan. Itu aman karena:

- **MergeDoc**: `'D'` bukan magic chunk automerge (`0x85 0x6f 0x4a 0x83`) → `AutoCommit::load`
  gagal → pemanggilnya cuma `warn!`. Bahwa kegagalan itu **tidak meninggalkan perubahan
  separuh jadi** dibuktikan `doc::wire_tests::merge_gagal_tak_menerapkan_perubahan_parsial` —
  test itu **gerbang** seluruh desain ini, termasuk varian "chunk automerge sah yang dipotong
  separuh". Kalau ia merah, rencananya batal dan sentinel wajib pindah ke ALPN sendiri
  (preseden `contacts.rs` `/1`).
- **AppendFeed**: bukan JSON → `serde_json::from_slice::<FeedEvent>` gagal → `ingest_gossip`
  `return` diam-diam.
- **Ephemeral**: satu-satunya jalur yang meneruskan payload mentah ke `/events`, jadi
  sentinel dihentikan di `topic_reader` sebelum sampai ke sana. Sebaliknya `/topics/publish`
  **menolak** payload aplikasi yang berawalan penanda ini — penerima memakai sentinel untuk
  memutuskan men-dial, dan aplikasi tak boleh bisa memalsukannya.

## Pengendalian amplifikasi

Satu colekan yang merambat ke N peer bisa berubah jadi N-1 dial serentak ke satu penulis.
Empat lapis, dari yang paling banyak memangkas:

| lapis | angka | kenapa |
|---|---|---|
| dedupe generasi | — | plumtree mengantar salinan yang sama lewat beberapa tetangga; nol dial, gratis |
| debounce per (topic, penulis) | 3 detik | sync selalu menarik keadaan TERKINI, jadi satu tarikan menutupi semua perubahan dalam jendela |
| jitter sebelum dial | acak 0–1,5 detik | rambatan plumtree di swarm kecil < 300 ms |
| jatah dial se-proses | `catch_up_slots` (8) | **semaphore yang sama** dengan catch-up & dorongan — total dial ALPN harus terbatas lintas semua pemicu |

Plus rem sisi penulis (1 detik per topic), supaya burst tulis tak melahirkan burst colekan.

**Tak satu pun lapis di atas boleh MEMBUANG colekan.** Yang tertahan debounce/rem
**dijadwalkan** (satu jadwal per pasangan, membawa generasi terbaru yang terkumpul), dan
tarikan yang gagal/timeout **melupakan penandanya** supaya colekan berikutnya masih bisa
mencoba. Alasannya spesifik: doc = snapshot kumulatif dan feed-sync menukar inventory penuh,
jadi tulisan yang tarikannya hilang sembuh sendiri saat ada tulisan **berikutnya** — yang
benar-benar hilang selalu tulisan **terakhir sebelum hening**, dan tak ada anti-entropy
periodik di kernel yang akan menambalnya.

Terukur: 5 tulisan 8 KB beruntun berjeda 0,5 detik pada rantai 8 peer → koneksi merge-sync
masuk di penulis bertambah **5**, bukan 5×7 — **dan** tulisan kelima (yang menabrak rem
penulis 1 detik maupun debounce penerima 3 detik) tetap sampai ke 7/7. Angka amplifikasi itu
tak boleh dibaca sendirian: "+5" juga konsisten dengan "sebagian besar peer cuma menarik
sekali dan tak pernah dapat tulisan terakhir".

## Gerbang & batasnya

Sentinel **tidak ditandatangani**. Yang menahannya: penerima hanya memproses colekan yang
`f`-nya sudah dikenal, plus dedupe/debounce/TTL/ember token dan jatah dial. **Bukan**
kriptografi — menandatanganinya butuh kunci topic yang untuk doc opaque tak selalu ada di
kernel.

Bacaan yang gampang keliru: gerbangnya dikenakan pada **`f`, yaitu sasaran dial-nya**,
bukan pada pengantar. Jadi
colekan palsu **tidak** bisa menyuruh kita men-dial "siapa pun" — hanya orang yang sudah ada di
lingkaran kita. Sisa vektornya karena itu jauh lebih kecil dari kedengarannya: pemborosan slot
dial ke kontak kita sendiri, bukan pelebaran paparan ke pihak luar.

Definisi "dikenal" di sini sengaja **tidak** memasukkan peer yang mendaftarkan dirinya sendiri
lewat koneksi ALPN masuk (`MemberSource::Wire`): `merge_sync`/`feed_sync` menerima koneksi di
balik `subscribed_as` saja, jadi siapa pun yang tahu id topic bisa masuk ke `topic_members` dan
sesudah itu colekannya lolos. Yang dipercaya cuma: kontak dikenal, anggota yang **aplikasi
sendiri** sebutkan saat subscribe (`MemberSource::App`), atau tetangga gossip yang sedang
online di topic itu.

Sisa yang diterima sadar: penyerang yang lolos gerbang bisa menyiarkan colekan ber-`f` =
penulis asli terus-menerus untuk menahan debounce penerima tetap segar. Sejak yang tertahan
**dijadwalkan** (bukan dibuang), efeknya tinggal penundaan ~3 detik per ronde, bukan
penyensoran.

Konsekuensi lain yang perlu jujur dicatat: colekan **melebarkan paparan dial** — `f` bisa peer
yang belum pernah kita dial untuk topic itu (mis. kontak dikenal yang selama ini tak pernah
aktif di sana). Kompensasinya gerbang kenal di atas, dan kedua sisi ALPN tetap memeriksa
langganannya sendiri (`subscribed_as`).

## Tarikan yang gagal wajib dijadwalkan ulang

Menganggap tarikan gagal "ditutupi dorongan terarah + catch-up saat `NeighborUp`/subscribe"
**tidak benar**, dan justru tidak benar pada topologi yang jadi harness resmi fitur ini.
Diperiksa satu per satu di rantai 8
peer: dorongan terarah baru menyala kalau penulis **menulis lagi** (nol — kasus yang
dibicarakan adalah tulisan terakhir sebelum hening); `catch_up_with` hanya saat subscribe
(nol untuk node yang sudah lama subscribe); `NeighborUp` hanya menarik dari tetangga plumtree
**langsung**, dan peer ujung rantai tak pernah jadi tetangga penulis (nol);
`spawn_gossip_health` cuma resubscribe topic yang hilang + rejoin topic tanpa tetangga (nol).
Sesudah satu tarikan gagal, tak ada apa pun yang tersisa.

Sekarang kegagalan melahirkan **rantai percobaan**, dan percobaan terakhir **dialihkan ke peer
lain** — sebab menarik dari penulis yang mati tak bisa berhasil menurut konstruksi, sedangkan
peer yang sudah memegang muatannya justru pasti ada di kasus yang melahirkan fitur ini:

| percobaan | sasaran | jeda | timeout |
|---|---|---|---|
| 1 | `f` (penulis) | — | 15 dtk (hole-punch memang butuh waktu) |
| 2 | `f` | 2 dtk | 5 dtk |
| 3 | `f` | 8 dtk | 5 dtk |
| 4 | **peer lain** — `delivered_from` → `online_peers` → anggota ter-`last_seen` terbaru | 30 dtk | 5 dtk |

Yang menahannya agar tak jadi badai:

- **`inflight` jadi satu-satunya eksklusi mutual.** `seen`+`pulled_at` tak boleh memegang
  peran itu: begitu `prune` mengusir keduanya di tengah dial, colekan berikutnya melahirkan
  rantai kedua untuk pasangan yang sama — jendela ~100 detik dengan retry.
- **Jatah retry terpisah** (`retry_slots`, 2 permit) diambil **sebelum** `catch_up_slots` (8).
  Tanpa itu, satu penulis mati di swarm 8 membuat tujuh rantai menahan 7 dari 8 slot selama
  belasan detik — dan yang kelaparan justru `catch_up_with` + `resync_topic`, dua jalur yang
  jadi jaring pengaman terakhir. `catch_up_slots` tetap atap total dial ALPN.
- **Backoff di-`sleep` di luar permit**, dan jitter **diacak ulang tiap percobaan** (sesudah
  berebut permit, task dilepas FIFO nyaris berbarengan dan retry berikutnya jadi lockstep).
- **Penghitung percobaan dikunci `(topic, penulis, generasi)`** — generasi baru berhak atas
  anggarannya sendiri. Dan saat anggaran habis, `pending` hanya dibuang kalau isinya masih
  generasi yang sama; kalau lebih baru, rantainya diteruskan untuk generasi itu. Membuangnya
  akan jadi persis pelanggaran yang seluruh desain ini ada untuk mencegah.
- **Sukses pun mengembalikan generasi yang menyusul** selagi kita menarik — colekan itu bisa
  mewakili tulisan yang mendarat sesudah snapshot yang barusan diambil.
- **Plafon 16 putaran seumur rantai**, tak pernah direset oleh percobaan ulang maupun oleh
  generasi baru. Tanpanya rantai bisa hidup selamanya dan GRATIS: cabang "generasi lebih baru"
  dan jalur sukses sama-sama mengembalikan `percobaan = 0`, dan percobaan ke-0 itu melewati
  `retry_slots`, memakai timeout penuh 15 detik, serta tak menagih token (token hanya ditagih
  saat rantai DIMULAI). Karena colekan tak ditandatangani, siapa pun yang lolos gerbang cukup
  menyiarkan generasi baru terus-menerus. Melewati plafon → rantai dilepas; colekan berikutnya
  memulai rantai baru yang membayar token lagi, jadi penulis jujur yang sibuk tetap tersinkron.

> **Gerbang kenal WAJIB tiga statement terpisah, bukan rantai `||`.** Temporary dalam satu
> `let` hidup sampai titik koma, jadi bentuk berantai memegang `contacts` + `topic_members`
> selagi menunggu `online_peers` — urutan `topic_members → online_peers`, kebalikan dari
> `resync_topic`. Itu ABBA, dan pemicunya bukan kasus langka: `||` baru sampai ke cabang ketiga
> justru untuk tetangga gossip biasa. Kalau terjadi, dua mutex itu mati permanen dan seluruh
> fabric ikut mati bersamanya.

### Atap ongkos dial

Ember token per node, **buta terhadap pengantar**: burst 8, isi ulang 1 per 3 detik. Ember
kosong → colekan **dijadwalkan**, bukan dibuang.

Dua jepitan di aritmetikanya, dan keduanya lahir dari kesalahan nyata: pembaginya dijenuhkan
sebelum `as u32` (profil release tanpa `overflow-checks` — pemotongan senyap bisa berbalik jadi
angka kecil), **dan** stempel `last` dijepit ke depan supaya tak pernah lebih tertinggal dari
waktu pengisian penuh. Jepitan kedua persis menutup cacat yang dilahirkan jepitan pertama:
tanpa itu, sesudah node diam sejam, tiap panggilan mengisi ember penuh lagi sementara stempelnya
cuma maju 24 detik — badai colekan sesudah masa diam meloloskan ratusan dial, bukan delapan.

Jujur soal apa yang dilindungi: **slot dial kita sendiri**, bukan korban. Node yang di-dial N
peer sekaligus tak tertolong — tiap node menghitung embernya sendiri. Ini dibeli oleh retry:
tanpa rantai percobaan, satu colekan palsu berongkos 1 dial; dengan rantai, 4.

Jatah **per-pengantar** ditolak, dan alasannya layak dicatat supaya tak diusulkan lagi: (a) di topologi rantai/hub satu tetangga hulu adalah pengantar untuk
hampir semua colekan menurut konstruksi (sampai 7 penulis berbeda di rantai 8, 15 di grup 16),
jadi ia memerahkan yang jujur; (b) `Lewati` saat jatah habis menghidupkan kembali pembuangan
senyap di lapis baru; (c) ia bisa dijadikan senjata sensor — penyerang cukup menerbitkan
colekan yang menghabiskan jatah tetangga **jujur** kita, sesudah itu colekan penulis asli lewat
jalur yang sama ikut mati; dan (d) melewatinya cuma butuh k identitas.

## Efek samping yang diinginkan

Akar ketaktransitifannya ikut hilang: tanpa colekan, topic yang muatannya selalu kebesaran
tak menghasilkan lalu lintas gossip sama sekali, jadi `presence_up` tak pernah terpicu dan
`online_peers`-nya mengering — dorongan terarah lalu kehilangan sasaran. Dengan colekan yang
mungil, topic itu punya lalu lintas lagi. Terukur: delta `msgs_data_recv` naik di **7 dari 7**
penerima saat tulisan kebesaran.

## Yang sengaja tidak dikerjakan

- Menaikkan `GOSSIP_WIRE_LIMIT` — `read_lp` memakai batas milik **penerima**, jadi
  menaikkannya memutus peer versi lama.
- Mengganti wire doc dari full-snapshot ke delta (`sync_generate`/`sync_receive`). Itu
  menghapus akar masalahnya, tapi proyek tersendiri dengan pertaruhan interop jauh lebih besar.
- Jalur besar untuk Ephemeral — tetap ditolak di muka.
- Penskalaan jitter terhadap ukuran swarm (di atas ~32 peer, 1,5 detik jadi sempit).
- `topic_members` tetap in-memory (restart = rehidrasi lewat catch-up), berbentuk
  `peer → {last_seen, tepercaya}` dengan cap 64. Pemangkasannya membuang yang **tak tepercaya
  dan paling lama tak terdengar** lebih dulu — kalau tidak, 64 identitas sekali pakai dari
  koneksi ALPN cukup untuk mengusir pembeli/penerbit diam yang justru jadi alasan daftar ini
  ada. Pemilihan sasaran dorongan: tetangga online mengisi paling banyak 5 dari 8 slot,
  sisanya dari anggota (terbaru dulu, diacak di antara 16 teratas) — "8 terbaru" murni
  membuat peer yang jarang bicara tak pernah kebagian giliran lagi.
- Skema ini **tidak epidemik**: semua penerima menarik dari `f` yang sama, dan penerima yang
  sudah merge tidak menyiarkan colekan lanjutan. Jadi "cap 8" ditukar dengan fan-in O(N) ke
  satu penulis, diredam jitter + debounce + jatah dial. Untuk swarm jauh lebih besar dari yang
  diuji (8), menarik dari `msg.delivered_from` (epidemik, sekaligus menghapus `f` sebagai
  perintah dial ke pihak ketiga) adalah arah lanjutan yang jelas — tapi ia butuh retry sendiri,
  sebab tetangga pengantar belum tentu sudah punya muatannya.

## Menguji

`plugins/DChat/harness/dchat-transport-e2e.sh --only=sentinel` (8 peer, **topologi rantai** — peer i
hanya diberi `members=[peer i-1]`, jadi peer ujung tak punya jalur dial langsung ke penulis;
dengan `members`=semua-peer, asersinya kosong karena `catch_up_with` jadi jalan pintas).

Aturan ukur yang berlaku: keadaan kanal diukur lewat **topic ephemeral berpayload mungil**,
jangan `docs/put` — probe berbasis `docs/put` menggemukkan topiknya sendiri sampai melewati
ambang dan menghasilkan kesimpulan terbalik (dua kali terjadi). Dan hanya
kolom `msgs_data_recv` di **penerima** yang sah sebagai bukti.
