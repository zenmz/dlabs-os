# Rencana: pesan DChat 1:1 tidak pernah terkirim di Windows (19-11-2026)

## 1. Yang diminta

Pemilik workspace mengirim pesan di DChat ke Boss DLabs. Pesannya tetap berikon jam dan tidak
pernah sampai, walaupun peer-nya tersambung. Ini perlu diperbaiki supaya DChat bisa dipakai
normal di Windows.

## 2. Yang sudah tercatat

- Log daemon P2P, 19-11-2026 jam 09.29.51 dan 09.39.16, tiap kali ada pesan dikirim:
  `mailbox: gagal siapkan titipan app=dchat id=0982709420…:1795055955812 error=gagal simpan outbox lokal: tulis mailbox envelope`.
- Pada saat yang sama, sinkronisasi kontak ke Boss DLabs sukses (`contact-sync tick sukses
  peer=655b991c…`). Jadi koneksinya jalan, yang gagal jalur pesannya.
- Komentar di `daemons/p2p/src/mailbox.rs:838–849` menjelaskan aturan "simpan ke disk dulu, baru
  kirim". Aturan itu sudah ada sejak commit awal (`b6ac1a2`, 11-09-2026).

## 3. Path kode

- `daemons/p2p/src/mailbox.rs:902` `mailbox_send()`, endpoint `POST /mailbox/send` yang dipanggil
  DChat.
- `mailbox.rs:918` memanggil `siapkan_titipan()`. Kalau gagal, `mailbox.rs:926–927` mencatat
  warning dan mengembalikan `ok: true, persisted: false` **tanpa mengirim pesannya**.
- `mailbox.rs:857–859` `siapkan_titipan()` menyimpan entri ke outbox lewat
  `MailboxOutboxStore::insert()`.
- `mailbox.rs:248–253` `path_for()` membentuk nama file `{msg_id}.json`. Id pesan DChat berbentuk
  `{endpoint}:{waktu}`, dan Windows tidak mengizinkan `:` di nama file. Jadi `insert()` di
  `mailbox.rs:257` selalu gagal di Windows.
- `mailbox.rs:261–265` `remove()` memakai `path_for()` yang sama untuk menghapus entri sesudah
  terkirim.
- `mailbox.rs:267–330` `all()`, `sweep_expired()`, dan `evict_lru_until_under()` membaca semua
  file `.json` di folder dan mengambil `msg_id` dari **isinya**, bukan dari nama file.

Pembanding: inbox (`mailbox.rs:400–413`) sudah aman karena nama file-nya dibentuk dari prefiks
pengirim dan hash SHA-256 `(app, id)`. Store lain (`custody.rs:385–393`, `blob_store.rs:183–186`)
hanya menerima id hex, jadi juga aman.

## 4. Ruang lingkup

- **a. Salinan:** hanya outbox. Inbox, custody, dan blob store sudah aman (lihat §3).
- **b. Data:** tidak ada DB. Nama file di `storage/daemons/p2p/mailbox/` berubah. Di Windows folder
  itu kosong, karena belum pernah ada yang berhasil ditulis. Di macOS bisa ada entri lama dengan
  nama `{msg_id}.json`.
- **c. Layanan lain:** tidak berubah. Kontrak `POST /mailbox/send` dan isi file tetap sama.
- **d. Izin dan menu:** tidak berlaku.
- **e. Wording:** tidak ada teks layar yang berubah.

File yang disentuh: `daemons/p2p/src/mailbox.rs` saja, termasuk test di dalamnya.

## 5. Rencana langkah

1. `path_for()` outbox membentuk nama file dari hash SHA-256 `msg_id` (hex), dengan pola yang
   sama seperti inbox. Nama ini aman di semua OS, dan sekaligus menutup celah `\` yang sekarang
   tidak ditolak (pengecekan lama cuma menolak `/` dan `..`).
2. `remove()` juga menghapus nama lama `{msg_id}.json` kalau ada dan aman. Tanpa ini, entri lama di
   macOS tidak terhapus sesudah terkirim dan dikirim ulang terus sampai kedaluwarsa.
3. Test Rust: `insert()` lalu `all()` dan `remove()` untuk id yang mengandung `:`, ditambah
   kontrol: entri bernama lama tetap terbaca dan terhapus oleh `remove()`.
4. `cargo test` di `daemons/p2p`, lalu build ulang `p2pd.exe` dan restart unit `p2p` lewat runner.
5. Uji di layar: kirim pesan DChat ke Boss DLabs. Ikon jam perlu berubah jadi centang, dan log P2P
   tidak lagi menulis `gagal simpan outbox lokal`.

## 6. Pertanyaan terbuka dan DUGAAN

- **DUGAAN:** pesan jam 09.03 yang sempat centang lewat jalur yang berbeda, atau dikirim sebelum
  jalur outbox dipakai DChat. Belum dicek. Ini tidak mengubah rencana, karena dua pesan sesudahnya
  gagal dengan error yang sama dan path kodenya jelas.
- Dua pesan yang sudah gagal ("testpeck" dan yang dikirim jam 09.39) tidak tersimpan di mana pun.
  Pesan itu tidak bisa dipulihkan, jadi perlu dikirim ulang sesudah perbaikan.

## Yang tidak dikerjakan

- Jawaban `ok: true` waktu penyimpanan gagal (`mailbox.rs:921–927`). Komentar di sana menyebut itu
  keputusan terbuka di `plugins/DChat/docs/`. Karena itu DChat tidak tahu pesannya gagal, dan
  ikonnya tetap jam.
- Gangguan DNS sementara yang sempat bikin P2P tidak bisa menemukan peer (09.20–09.31).
