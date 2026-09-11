# Pipa `doc()` — Fabric Dokumen Generik

> Index folder: [`README.md`](README.md). Untuk kontrak route persis, lihat
> [`10-transport-api.md`](10-transport-api.md) §Empat pipa.

`ctx.p2p.doc(topic)` memberi plugin apa pun **ruang key-value CRDT** sendiri — task board,
handover tim, chat, dsb — tanpa kernel tahu skema di atasnya. Ini Langkah 1 dari arah
[P2P sebagai Mesh Fabric](../../../10-planning/30-p2p-mesh-fabric.md) (rencana + alasan
lengkap di sana).

- **`DocStore`** — KV flat-scalar di atas `ROOT`: `put(key, value)`/`delete(key)`/`entries()`.
  Value **opaque** bagi daemon (string JSON di-`JSON.stringify`/`parse` di SDK) → daemon
  netral-domain. Concurrency **field-level** dicapai konsumen lewat sub-key (mis.
  `task:1:status` vs `task:1:assignee` = dua key terpisah → LWW per-field).
- **Wire & sync** — varian gossip `DocOp{key,value?,op}` (`op` `put`|`delete`) di topic-nya
  sendiri; catch-up via ALPN sync generik. `merge_and_emit` men-diff key sebelum/sesudah
  merge → emit event SSE `change` `{topic,key,value?,op}`.
- **Endpoint** — `POST /docs {topic,members}` (join), `POST /docs/put {topic,key,value}`,
  `POST /docs/put_many {topic,entries:[{key,value}]}`, `POST /docs/delete {topic,key}`,
  `POST /docs/forget {topic}`, `GET /docs/entries?topic=`, `POST /docs/key` (daftar kunci
  enkripsi topik, lihat §Enkripsi value), `GET /docs` (daftar doc). Browser bicara langsung
  ke daemon (tanpa Laravel). ⚠️ **Tak ada batas ukuran value yang ditegakkan** — `doc_put`
  tidak memeriksa panjang. (Dokumen ini pernah menyebut `MAX_DOC_VALUE` 256 KB; konstanta itu
  tidak pernah ada di kernel. Jangan andalkan batas yang tak diberlakukan.)
- **`put_many` — kenapa ada.** Wire doc = snapshot **penuh** per tulis, jadi
  menulis N kunci lewat N panggilan `/docs/put` berarti N serialisasi dokumen yang tiap kali
  makin besar: **kuadratik terhadap N**. `put_many` menumpuk mutasinya dalam SATU
  `write_and_broadcast` → satu simpan, satu broadcast. **Batas 100 entri per panggilan**, dan
  angkanya ditentukan **bus event**, bukan biaya menulis: `put_entries` memancarkan satu event
  `change` per key dalam loop tanpa satu pun `await`, sementara `node.events` cuma
  `broadcast::channel(512)`. Batas 500 (angka pertama) berarti satu panggilan melahap nyaris
  seluruh kapasitas bus sekaligus → pelanggan `/events` kena `Lagged` dan kehilangan SELURUH
  burst, dan itu **tak terpulihkan** (penangan `lagged` di FE hanya menarik ulang presence &
  pin_status, tak ada apa pun untuk `change`). Alasan kedua tetap berlaku: satu permintaan tak
  boleh menahan mutex `node.docs` (satu untuk SELURUH doc) berlama-lama. `doc_put` kini pembungkus tipis di
  atasnya supaya tak ada dua jalur tulis yang bisa menyimpang diam-diam.
- **`forget` — hapus doc per-topic, LOKAL.** Bukan "hapus untuk semua orang": peer lain tetap
  memegang salinannya, dan itu satu-satunya semantik jujur di jaringan tanpa server. Empat
  langkah, dan melewatkan salah satu berarti docnya lahir kembali **tanpa satu pun error**:
  (1) tandai `node.forgotten` — gerbang untuk merge yang sudah terlanjur lolos pemeriksaan
  langganan tapi belum mendapat kunci `docs`; (2) buang store dari memori + hapus berkas
  `{topic}.automerge`, yang sekaligus mencegah resubscribe-dari-disk memanggilnya kembali saat
  boot; (3) cabut langganan gossip **dan** batalkan task readernya lewat `node.topic_readers` —
  membuang `GossipSender` saja tak cukup, iroh-gossip baru benar-benar keluar saat sender DAN
  receiver sama-sama di-drop; (4) lupakan kunci topiknya. Gerbang `forgotten` **dicabut** oleh
  `join_doc` dan oleh tulis lokal apa pun — kalau tidak, percakapan yang dihapus lalu disapa
  ulang akan tergabung dengan rapi sambil menolak setiap snapshot yang masuk. Di `join_doc`
  pencabutan itu terjadi **dua kali**, sebelum DAN sesudah `ensure_subscribed`, dan keduanya
  wajib: yang di depan menyelamatkan catch-up proaktif di dalam `ensure_subscribed` dari
  ditolak gerbang sendiri, yang di belakang menyelamatkan dari `forget` yang mendarat di
  `await` panjang itu — tanpanya, join berakhir "tersubscribe tapi tergerbang" dan percakapannya
  diam seumur sesi karena FE mencatatnya di set `joined` dan tak pernah men-join ulang. Byte blob TIDAK
  ikut terhapus (beralamat-isi, bisa dirujuk percakapan lain). Batas yang diketahui: tulis
  lokal yang berjalan **persis bersamaan** dengan `forget` bisa membuat ulang docnya — jendela
  mikrodetik, dan hasilnya percakapan berisi satu pesan baru, bukan riwayat lama.
- **`disiarkan` di jawaban tulis.** `/docs/put`, `/docs/put_many`, dan `/docs/delete` membawa
  `disiarkan: true|false`. `false` = tulisannya tersimpan di disk tapi **tidak** menyeberang,
  karena topicnya tak tersubscribe; pemulihannya lewat `resubscribe_missing_topics` (tick 5
  menit). Sebelum ini keadaan itu nol jejak — tak ada cabang `else`, tak ada log — sehingga
  pesan DChat, balasan proxy AI, dan pembaruan direktori sama-sama bisa mendarat di disk lokal
  sambil dilaporkan sukses. Kernel tetap buta domain: ia melaporkan faktanya, konsumen yang
  memutuskan apakah centang "terkirim" pantas ditampilkan.
- **SDK** — `ctx.p2p.doc(topic)` → `{ join(members), put(key,val), putMany(entries), del(key),
  forget(), get(key), entries(), subscribe(cb) }`. `entries()` balikkan objek `{key: value}`
  (sudah di-parse); `subscribe(cb)` filter event `change` by topic + parse value.
- **Invariant `TopicMode`.** Satu topic hanya boleh satu jenis seumur hidup proses —
  ditegakkan di `join_*` (tolak eksplisit kalau topic sudah dipakai jenis lain) & jalur
  put/send (kirim lintas-jenis ditolak, bukan hilang diam-diam). Gate sync per-ALPN juga
  per-jenis — cegah peer menyuntik dokumen jenis salah ke disk.
- **Subscribe gossip = runtime state, TIDAK persisten** (`node.topics`, in-memory di
  `fabric.rs`) — beda dari isi dokumennya sendiri yang persisten di disk
  (`{topic}.automerge`). Artinya `join()` yang di-trigger consumer (browser) HARUS
  diulang tiap proses daemon start ulang, kalau tidak topic itu "lupa" & gossip masuk
  tak diterima sampai ada yang join lagi.
- **Memuat doc TIDAK membuat berkasnya.** `DocStore::load_or_create` tak boleh memanggil
  `save()` di dalam dirinya: sekadar MEMBACA sebuah topic lewat `get_or_load` — dan
  `GET /docs/entries?topic=<apa saja>` melakukan persis itu — akan meninggalkan
  `{topic}.automerge` kosong di disk. Akibatnya baru muncul di boot berikutnya lewat resubscribe-dari-disk (poin di
  bawah): daemon berlangganan topic yang tak pernah sengaja di-join, lalu catch-up mengisinya.
  Untuk topic yang baru dilupakan, riwayat yang sudah dihapus hidup kembali — dan hanya
  kadang-kadang, tergantung apakah catch-up sempat selesai. Sekarang `load_or_create` murni
  memuat; yang memang ingin berkasnya ada walau kosong (`join_doc`, `ContactStore`) memanggil
  `save()` terang-terangan. Penjaga: test `memuat_doc_tak_membuat_berkasnya`.
- **Resubscribe otomatis dari disk** (`resubscribe_missing_topics`, `tasks.rs`) — saat boot
  DAN tiap tick `spawn_gossip_health`, semua file `{topic}.automerge` yang SUDAH ADA di
  `docs_dir` (dari sesi sebelumnya) tapi belum ada di `node.topics` di-`ensure_subscribed`
  ulang otomatis (bootstrap dial pakai seluruh kontak yang dikenal). Berkala, bukan sekali
  saat boot, karena reader yang mati mencabut entri langganannya sendiri. Ini yang bikin pipa `doc()` benar-benar tahan browser/plugin consumer
  mati — begitu sebuah topic PERNAH di-join sekali (oleh consumer mana pun), daemon akan
  terus menjaga langganannya sendiri lintas restart, tanpa perlu consumer join ulang.
  Kernel tetap buta domain di sini: cuma baca nama file, tak tahu itu conversation/task
  board/apa.
  - **Bootstrap dial pakai `ContactStore`** — kalau dua peer belum pernah saling
    `addContact()` (cuma pernah `POST /docs` mentah tanpa lewat alur kontak), resubscribe
    tetap sukses LOKAL tapi gossip butuh waktu jauh lebih lama nemu peer lain lagi
    (fallback ke discovery LAN/relay tanpa hint alamat). Diverifikasi 2026-07-27: pesan
    yang terkirim saat kontak belum terdaftar butuh ~menit buat sampai; setelah jadi
    kontak resmi, catch-up setelah restart konsisten dalam hitungan detik.

## Enkripsi value per-topic (WS-E-P1)

Value doc bisa dienkripsi **per-topic** supaya isi (mis. chat 1:1) tak plaintext di kabel
gossip — kernel tetap **buta arti** value, cuma tahu "topik ini terenkripsi".

- **Registrasi kunci — `POST /docs/key`** (`doc.rs::set_doc_key`), disimpan in-memory di
  `node.topic_keys` (topic hex → **daftar** kunci 32-byte, `state.rs`; di-set ulang FE tiap
  buka percakapan, tak dipersist). Daftar, bukan satu kunci, karena topik yang kuncinya
  dirotasi (mis. grup DChat saat anggota dikeluarkan) tetap menyimpan pesan lama terenkripsi
  dengan kunci saat itu — CRDT tak menulis ulang riwayat. Yang **terakhir didaftarkan** dipakai
  mengenkripsi; saat mendekripsi **semua** dicoba. Batas `MAX_TOPIC_KEYS = 64`, memotong yang
  paling lama — dan **wajib sama** dengan batas riwayat kunci di sisi konsumen (untuk DChat:
  `lib/groups.js::MAX_KEYS`), karena kunci yang tak muat di kernel tetap tersimpan di konsumen
  tapi tak pernah bisa membuka apa pun. Selisih 8-vs-16 pernah mematikan riwayat grup yang
  melewati rotasi ke-8, senyap — tanpa galat apa pun di kedua sisi.
  Dua bentuk:
  - `{topic, peer}` → **1:1**: derive ECDH X25519 dari `enc_pubkey` peer (yang sudah
    terverifikasi tanda tangan, lihat [`20-contacts-directory.md`](20-contacts-directory.md)
    `enc_pubkey_of`). Deterministik — kedua sisi dapat kunci sama tanpa tukar apa pun.
  - `{topic, key_hex}` → **grup**: kunci simetris acak dari pemanggil.
- **Marker per-value** `\x01dlenc1:{hex(nonce)}:{hex(ciphertext)}` (ChaCha20-Poly1305).
  **Backward-compat**: plaintext JSON tak pernah diawali `\x01`, jadi value tanpa marker =
  plaintext lama (dibiarkan apa adanya) — campur plaintext+ciphertext aman saat migrasi.
- **Alur**: `doc_put` enkripsi value SEBELUM simpan+broadcast (gossip snapshot otomatis bawa
  ciphertext), tapi emit **plaintext** ke SSE lokal (browser node ini). `doc_list_entries` &
  `merge_and_emit` **dekripsi** value bertanda saat serve/emit → konsumen selalu lihat
  plaintext. Bertanda tapi belum ada kunci → dikembalikan apa adanya (tak crash, self-heal
  begitu FE set kunci lalu baca ulang).
- **Grup — AKTIF** (enkripsi grup). DChat generate `keyHex` acak 32-byte per
  grup (`groups.js::genGroupKey`, disimpan localStorage bareng grup), lalu daftarkan lewat
  `setDocKey(topic,{keyHex})` di cabang grup `ensureJoined`/`open`. Distribusi kunci
  **menumpang undangan grup** (`dchat:invite:` — pesan 1:1 yang **sudah** terenkripsi ECDH di
  mailbox, jadi keyHex tak bocor di kabel): payload undangan bawa field `keyHex`, penerima
  `upsertGroupByTopic` menyimpannya (idempoten, tak menimpa bila sudah ada).
  Metadata key doc tetap plaintext (batasan sadar, konsisten 1:1). Kernel tetap buta-arti.
- **Rotate-on-membership-change DITUNDA.** `topic_keys` = **satu kunci per topik** (bukan
  keyring), dan FE cuma simpan satu keyHex per grup. Mengganti kunci → value lama (terenkripsi
  kunci lama) gagal `dec_value` → seluruh riwayat grup pra-rotasi tampil sbg marker `dlenc1`
  bagi SEMUA anggota (termasuk yg tinggal), muncul setelah reload. Rotasi yang benar butuh
  **keyring per-topik di kernel** (coba tiap kunci saat decrypt) + **histori kunci di FE**
  (re-register semua kunci saat open) supaya riwayat lama tetap terbaca. Follow-up terpisah.

Konsep konvergensi CRDT & catch-up sync yang mendasari pipa ini dijelaskan di
[`00-konsep-topologi.md`](00-konsep-topologi.md) §Decentralized DB.
