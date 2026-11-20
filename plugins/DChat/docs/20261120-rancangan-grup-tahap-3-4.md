# Rancangan chat grup tahap 3–4 — penyimpanan di node, admin, mailbox, keluar, nama dan foto

Tanggal: 20-11-2026. Status: nomor 1–4 dikerjakan dan ter-push ke `main` di `0b1457f`, lihat §8.
Belum diuji di browser; uji menunggu semua node terpasang versi baru. Rancangan masih menunggu
review Boss DLabs.

Lanjutan dari `20261120-analisa-chat-grup-dchat.md`. Dokumen itu mencatat risikonya (R1, R2, R3)
dan fiturnya (G-F3, G-F5, G-F6). Dokumen ini berisi rancangannya. Nomor di bawah mengikuti urutan
yang diusulkan ke pemilik workspace:

1. Grup dan kuncinya disimpan di node (R1).
2. Admin grup (R3, G-F6).
3. Pesan grup dititip lewat mailbox (R2).
4. Keluar grup (G-F3), lalu ganti nama dan foto grup (G-F5).

Call grup (G-F8) tidak masuk. Pekerjaan itu tetap menunggu keputusan TURN.

Sumber yang dibaca: `frontend/lib/groups.js`, `frontend/stores/groups.svelte.js`,
`frontend/stores/conversations.svelte.js`, `frontend/service.js`,
`Listeners/PackageTransferListener.php`, `DChatServiceProvider.php`, core
`app/Listeners/MailboxMessageFoldListener.php`, `app/Services/P2pService.php`, dan kernel
`daemons/p2p/src/doc.rs` serta `state.rs`.

## 0. Fakta yang membentuk rancangan ini

- **Kernel tidak menyimpan kunci topik.** `topic_keys` hanya di memori daemon. Isi doc di disk
  terenkripsi. Kalau tidak ada yang mendaftarkan kunci sesudah daemon restart, doc grup tidak
  bisa dibaca dan tidak bisa ditulisi dengan benar.
- **Kunci terakhir yang didaftarkan jadi kunci enkripsi.** `remember_topic_key` menaruh kunci baru
  di depan daftar. Akibatnya, kalau listener inti yang melipat pesan mailbox memanggil
  `setDocKey(topic, peer)` untuk topic grup, kunci ECDH 1:1 naik ke depan. Tulisan berikutnya ke
  doc grup jadi terenkripsi dengan kunci yang salah. Jadi pesan grup lewat mailbox **tidak boleh**
  lewat jalur `msg_type: 'msg'` yang sekarang.
- **Listener inti hanya melipat `msg_type: 'msg'`.** Tipe lain diabaikan. Ini membuka jalan untuk
  tipe baru milik grup yang diproses oleh listener paket DChat sendiri.
- **Paket DChat sudah punya pola listener sisi server.** `PackageTransferListener` mendengar
  `P2pInboundEvent` dan didaftarkan di `DChatServiceProvider`. Listener grup bisa mengikuti pola
  yang sama tanpa menyentuh core (ADR-003).
- **README paket menyatakan backend DChat sengaja tidak memuat semantik percakapan.** Nomor 1 dan 3
  mengubah keputusan itu. Perubahannya perlu dicatat di README paket di commit yang sama.

## 1. Grup dan kuncinya disimpan di node (R1)

### Masalah

Daftar grup, anggota, dan riwayat kuncinya hanya ada di localStorage
(`dchatv2.groups.<endpoint_id>`). Kalau data browser dihapus atau DLabsOS dibuka dari browser
lain, grup hilang. Riwayatnya juga tidak terbaca lagi karena kuncinya ikut hilang.

### Rancangan

**Tabel baru `dchat_groups`** di database paket (migration di `database/migrations/`):

| Column | Isi |
|---|---|
| `topic` | Primary key, 64 hex. |
| `owner_endpoint_id` | Identitas node pemilik baris, sama dengan namespace localStorage sekarang. |
| `title` | Nama grup. |
| `members` | JSON, daftar `endpoint_id` anggota selain diri sendiri. |
| `admins` | JSON, daftar admin (lihat nomor 2). Kosong untuk grup lama. |
| `keys` | JSON `[{hex, epoch}]`, maksimal 64. Disimpan dengan cast `encrypted:array` Laravel. |
| `avatar` | Nullable, lihat nomor 4. |
| `left_at` | Nullable, terisi kalau kita sudah keluar dari grup. |
| `created_at`, `updated_at` | Standar. |

Kunci dienkripsi dengan `APP_KEY`, bukan disimpan polos. Ini setara dengan localStorage dari sisi
keamanan (satu mesin, satu pengguna, ADR-001), tapi tidak ikut terbaca kalau file SQLite
disalin sendirian. `app/KeyVault/` tidak dipakai: brankas itu untuk hot-key yang dibuka dengan
passphrase, sedangkan kunci grup harus bisa dipakai daemon tanpa interaksi.

**Endpoint baru** di `routes.php`, di prefix `api/plugins/dchat` dengan middleware
`browser.origin` yang sama:

- `GET /groups` — semua grup milik identitas aktif.
- `PUT /groups/{topic}` — simpan keadaan satu grup secara utuh (upsert).
- `DELETE /groups/{topic}` — hapus grup dari node ini.

**Frontend**:

- `lib/groups.js` tetap jadi tempat aturan (epoch, batas 64, normalisasi grup lama).
  `saveGroups` ditambah satu langkah: kirim grup yang berubah ke `PUT /groups/{topic}`.
- `groups.boot()` membaca `GET /groups` lalu menggabungkannya dengan localStorage. Aturan gabung:
  kunci digabung lewat `mergeGroupKey` (epoch tertinggi menang), anggota dan nama mengikuti
  `updated_at` terbaru.
- **Migrasi sekali jalan**: kalau server kosong tapi localStorage berisi, semua grup lokal
  di-upload. Tidak ada yang dihapus dari localStorage. localStorage tetap jadi cache.
- Kalau `PUT` gagal (mis. server sedang restart), perubahan tetap tersimpan di localStorage dan
  dikirim ulang di `boot()` berikutnya.

**Pendaftaran kunci ke daemon dari sisi server.** Backend DChat mendaftarkan semua kunci grup ke
daemon (`POST /docs/key` dengan `key_hex`) di dua saat:

- sebelum listener grup (nomor 3) menulis pesan ke doc grup;
- sesudah daemon terdeteksi restart, supaya doc grup bisa ditulis walau belum ada tab terbuka.

Kunci didaftarkan dari epoch tertua ke terbaru, sama seperti FE, supaya kunci terbaru tetap di
depan. `P2pService` sekarang hanya punya `setDocKey(topic, peer)`. Butuh varian `key_hex`. Ini
penambahan kecil di core yang tetap buta domain: PHP hanya meneruskan hex ke endpoint daemon yang
memang sudah menerimanya.

### Batas

- Kalau `APP_KEY` diganti, kunci grup di tabel tidak bisa dibuka. localStorage masih jadi
  cadangan selama browser yang sama belum dibersihkan.
- Grup tetap per node. Membuka DLabsOS dari browser lain di **node yang sama** sudah tertolong.
  Pindah ke **node lain** tetap butuh undangan ulang dari anggota.

## 2. Admin grup (R3, G-F6)

### Masalah

Semua anggota bisa mengeluarkan anggota lain dan merotasi kunci. Penerima menerima rotasi dari
anggota mana pun. Dua anggota bisa saling mengeluarkan, dan daftar anggota di tiap node jadi
berbeda.

### Rancangan

**Peran.** Grup punya daftar `admins`. Pembuat grup jadi admin pertama. Admin bisa lebih dari satu.

**Yang hanya boleh dilakukan admin:**

- menambah anggota;
- mengeluarkan anggota (sekaligus rotasi kunci);
- menjadikan atau mencabut admin.

**Yang boleh dilakukan semua anggota:** kirim pesan, ganti nama dan foto grup (mengikuti default
WhatsApp), dan keluar dari grup.

**Keanggotaan diturunkan dari log pesan sistem, bukan disimpan terpisah.** Ini perubahan
terpenting. Sekarang tiap node menyimpan daftar anggotanya sendiri, dan pesan sistem cuma
menambal daftar itu. Di rancangan ini:

- Grup baru menulis pesan sistem pembuka `sys: {type: 'create', members, admins}`.
- Daftar anggota dan admin dihitung ulang dengan menelusuri semua pesan sistem di doc grup,
  diurutkan berdasarkan waktu. Tiap pesan sistem diperiksa: apakah penulisnya admin **pada saat
  itu**? Kalau tidak, pesan itu dilewati.
- Hasilnya sama di semua node yang punya isi doc yang sama, karena doc CRDT konvergen. Daftar
  anggota di tabel dan localStorage cuma cache dari hasil hitung itu.
- Fungsi hitungnya murni dan bisa dites tanpa browser: `foldMembership(sysMessages)` di
  `lib/groupsys.js`, menggantikan `applySys` yang sekarang.

**Jenis pesan sistem** (melanjutkan kontrak `sys` yang sudah ada di README):

| `type` | Isi | Siapa yang sah menulis |
|---|---|---|
| `create` | `members`, `admins` | Pembuat grup, hanya sekali (yang tertua menang). |
| `add` | `members` | Admin. |
| `remove` | `members` | Admin. |
| `promote` | `members` | Admin. |
| `demote` | `members` | Admin. |
| `leave` | — | Diri sendiri (lihat nomor 4). |
| `rename` | `title` | Anggota mana pun. |
| `avatar` | — | Anggota mana pun. |

**Rotasi kunci** (`dchat:groupkey:`) diterima hanya dari admin. Aturan epoch yang sekarang tetap
berlaku.

**Admin terakhir keluar atau dikeluarkan.** Anggota tertua (urutan masuk paling awal di log)
otomatis jadi admin. Aturan ini dihitung oleh `foldMembership`, jadi tidak perlu pesan tambahan
dan hasilnya tetap sama di semua node.

**Undangan** membawa `admins` supaya penerima baru langsung tahu siapa admin sebelum sempat
menarik log doc.

### Grup lama dan peer versi lama

- **Grup yang sudah ada** tidak punya pesan `create`, jadi tidak ada admin. Grup ini tetap di
  **mode terbuka**: semua anggota boleh menambah dan mengeluarkan, persis seperti sekarang. Tidak
  ada cara aman untuk menentukan pembuatnya, dan mengklaim admin secara sepihak justru membuka
  celah yang sama dengan R3.
- **Peer versi lama di grup baru** tidak mengenal admin. Kalau ia mengeluarkan anggota, peer versi
  baru menolak perubahan itu, dan daftar anggota di peer lama jadi berbeda. Karena itu fitur admin
  baru efektif kalau semua anggota sudah memakai versi baru. Pesan sistem tetap membawa teks yang
  terbaca, jadi peer lama tetap melihat apa yang terjadi.

### UI

- Panel anggota menandai admin dengan label "Admin".
- Tombol "Tambah anggota", "Keluarkan", dan "Jadikan admin" hanya muncul untuk admin.
- Grup mode terbuka tidak berubah tampilannya.

## 3. Pesan grup dititip lewat mailbox (R2)

### Masalah

Pesan grup hanya menyebar lewat sync doc antar anggota yang sedang online. Kalau pengirim offline
sebelum penerima online, dan tidak ada anggota ketiga yang online di saat yang sama, pesannya
tertahan.

### Rancangan

**Tipe mailbox baru `gmsg`** di app `dchat`, terpisah dari `msg`. Alasannya ada di §0: listener
inti tidak boleh menyentuh topic grup.

Payload: `{topic, author, ts, text | file | sys, replyTo}`, sama bentuknya dengan `msg`. Id
korelasinya `{author}:{ts}`, jadi dedupe kernel per `(app, id)` tetap berlaku.

**Pengirim** (`service.send`, `sendFileMessage`, `sendSystem`) menitipkan salinan hanya ke anggota
yang **tidak sedang terhubung** (berdasarkan `pinnedLinks`). Anggota yang online menerima lewat
sync doc seperti biasa. Biaya kiriman berlipat hanya untuk anggota yang offline.

Ada risiko kecil: anggota terlihat terhubung, lalu putus sebelum sync selesai. Untuk menutupnya,
salinan juga dikirim ke anggota yang **belum** menulis receipt `delivered` dalam 30 detik. Angka
30 detik masih usulan dan bisa disesuaikan sesudah uji.

**Penerima, sisi server.** Listener baru `Listeners/GroupMailboxFoldListener.php` di paket DChat
memproses `gmsg`:

1. Cari grupnya di `dchat_groups`. Kalau topic tidak dikenal atau pengirimnya bukan anggota,
   frame diabaikan.
2. Daftarkan kunci grup ke daemon (lihat nomor 1).
3. Tulis ke doc dengan key `msg:{author}:{ts}`. Sifatnya idempoten, sama seperti jalur 1:1.
4. Untuk pesan file, tarik byte dari pengirim (pola sama dengan `pullFileBytes` di listener inti).

**Penerima, sisi browser.** `onMailboxMsg` di `service.js` ikut memproses `gmsg` supaya pesan
langsung tampil saat tab terbuka.

**Status pesan** tidak berubah. Model WhatsApp dari tahap 2 tetap memakai receipt di doc. Mailbox
hanya menambah jalur kirim, bukan sumber status.

### Ketergantungan

Nomor 3 butuh nomor 1. Tanpa kunci di sisi server, listener tidak bisa menulis ke doc grup saat
tidak ada tab terbuka.

## 4. Keluar grup (G-F3), ganti nama dan foto (G-F5)

### Keluar grup

- Tombol "Keluar dari grup" di panel anggota.
- Yang terjadi: tulis `sys: {type: 'leave'}`, isi `left_at`, lalu composer dinonaktifkan dengan
  teks "Kamu sudah keluar dari grup ini". Riwayat tetap bisa dibaca, seperti WhatsApp.
- "Hapus grup" tetap ada, dan tetap menghapus grup beserta riwayatnya dari perangkat ini.
- **Rotasi kunci sesudah ada yang keluar** dilakukan oleh admin. Node admin yang pertama melihat
  pesan `leave` langsung merotasi kunci. Kalau tidak ada admin yang online, rotasi menunggu
  sampai ada. Selama itu, anggota yang keluar secara teknis masih bisa membaca pesan baru. Ini
  perlu disampaikan apa adanya di README.
- Admin terakhir yang keluar: hak admin pindah otomatis (lihat nomor 2).

### Ganti nama grup

- Anggota mana pun bisa mengganti nama lewat header grup.
- Ditulis sebagai `sys: {type: 'rename', title}` dengan teks yang terbaca, mis.
  "Ani mengganti nama grup jadi Tim Rilis". Nama terbaru dihitung oleh `foldMembership`.

### Ganti foto grup

- Foto diperkecil di browser ke 256×256 JPEG, target di bawah 32 KB.
- Disimpan **langsung di doc** dengan key `meta:avatar` (LWW), bukan lewat blob. Alasannya: jalur
  blob hanya mau mengirim ke kontak yang dikenal (batas yang sudah tercatat di tahap 2), sedangkan
  foto grup harus sampai ke semua anggota.
- Pemberitahuannya lewat `sys: {type: 'avatar'}`.
- Kekurangannya: doc CRDT tidak menyusut, jadi tiap ganti foto menambah ±32 KB ke riwayat doc.
  Ini wajar untuk sesuatu yang jarang diganti.

## 5. Urutan kerja dan perkiraan ukuran

| Urutan | Pekerjaan | Ukuran | Yang disentuh |
|---|---|---|---|
| 1 | Penyimpanan grup di node | Sedang | migration, model, controller, route, `P2pService` (core, varian `key_hex`), `lib/groups.js`, `stores/groups.svelte.js` |
| 2 | Admin dan `foldMembership` | Sedang–besar | `lib/groupsys.js`, `stores/groups.svelte.js`, `conversations.svelte.js`, `ThreadHeader.svelte` |
| 3 | Keluar grup, ganti nama, ganti foto | Sedang | `stores/groups.svelte.js`, `ThreadHeader.svelte`, `Composer.svelte`, `ChatSidebar`/avatar |
| 4 | Mailbox grup | Sedang | `service.js`, listener baru di paket, `DChatServiceProvider.php` |

Mailbox ditaruh terakhir walaupun di daftar usulan ada di nomor 3. Alasannya: listener grup lebih
aman kalau aturan anggota (nomor 2) sudah ada, supaya frame dari bukan-anggota bisa ditolak
dengan aturan yang sama.

Tiap langkah selesai dengan: `npm run test:js`, `npm run build`,
`php artisan test plugins/DChat/Tests`, dan CommentConvention.

## 6. Cara uji (manual di browser)

Butuh tiga node: Windows (mesin ini), Mac, dan satu node ketiga. Kalau node ketiga tidak ada,
skenario mailbox dan admin hanya bisa diuji sebagian.

1. **Penyimpanan di node.** Buat grup `Uji Grup Node`, kirim pesan, lalu hapus localStorage
   browser dan reload. Grup dan riwayatnya mesti muncul lagi.
2. **Admin.** Pembuat mengeluarkan anggota: berhasil. Anggota biasa: tombolnya tidak muncul.
   Rotasi kunci palsu dari anggota biasa (lewat peer versi lama) mesti ditolak.
3. **Admin pindah.** Admin satu-satunya keluar. Anggota tertua mesti jadi admin di semua node.
4. **Keluar grup.** Anggota keluar, riwayat masih terbaca, composer nonaktif. Admin melihat pesan
   sistem dan kunci terotasi.
5. **Nama dan foto.** Ganti nama dan foto dari anggota biasa. Muncul di semua node.
6. **Mailbox.** Node A kirim pesan grup, lalu daemon A dimatikan. Node B yang tadinya offline
   dinyalakan tanpa membuka tab. Sesudah tab B dibuka, pesan dari A mesti sudah ada.

## 7. Yang perlu diputuskan

1. **Arah penyimpanan di node** (tabel paket, kunci dienkripsi `APP_KEY`). Ini mengubah
   pernyataan README bahwa backend DChat tanpa semantik percakapan. Usulan: setuju, dan catat di
   README paket.
2. **Penambahan kecil di core**: `P2pService::setDocKey` menerima `key_hex`. Usulan: setuju,
   karena tetap buta domain.
3. **Grup lama tetap mode terbuka** (tanpa admin). Usulan: setuju.
4. **Ganti nama dan foto boleh oleh semua anggota** (default WhatsApp). Alternatifnya hanya admin.
   Usulan: semua anggota.
5. **Jeda 30 detik** sebelum salinan mailbox dikirim ke anggota yang belum menerima. Usulan: mulai
   dari 30 detik, disesuaikan sesudah uji.

## 8. Yang sudah dikerjakan (20-11-2026)

### Nomor 1 — grup disimpan di node

Ter-push di `0b1457f`, belum diuji di browser.

- Backend: migration `dchat_groups`, model `ChatGroup` (kunci dengan cast `encrypted:array`),
  `GroupController` (`GET /groups`, `PUT /groups/{topic}`, `DELETE /groups/{topic}`), dan pesan
  error `daemon_unreachable` di `lang/`. Kolom `admins`, `avatar`, dan `left_at` belum dibuat;
  kolom itu ditambah bersama nomor 2 dan 4 supaya tidak ada kolom yang belum dipakai.
- Frontend: `lib/groups.js` memberi cap `updatedAt` dan memberi tahu store tiap ada perubahan.
  `lib/groupsync.js` (baru) berisi aturan gabung dan antrean. Store grup mengirim perubahan ke
  node, dan saat boot menggabungkan salinan node dengan localStorage.
- Test: `Tests/Feature/GroupStoreTest.php` (8 test) dan `lib/__tests__/groupsync.test.js`
  (8 test). Seluruh test JS DChat (131) lulus, build bersih, CommentConvention dan pint lulus.
- **Belum dikerjakan dari rancangan §1:** pendaftaran kunci grup ke daemon dari sisi server, dan
  varian `key_hex` di `P2pService::setDocKey`. Yang memakainya cuma listener mailbox grup, jadi
  keduanya dipindah ke nomor 3 (mailbox). Sampai saat itu, kunci tetap didaftarkan oleh browser
  seperti sebelumnya.

Cara uji:

1. Jalankan `php artisan migrate`, `npm run build`, lalu `php artisan octane:reload`.
2. Buka DChat dengan grup yang sudah ada. Di DevTools, `GET /api/plugins/dchat/groups` mesti
   berisi grup itu (migrasi otomatis dari localStorage).
3. Buat grup `Uji Grup Node`, kirim satu pesan.
4. Hapus key `dchatv2.groups.*` dan `dchatv2.groupsync.*` dari localStorage, lalu reload. Grup
   mesti muncul lagi dan pesan lamanya mesti terbaca.
5. Di DevTools, set Network ke Offline, buat grup `Uji Grup Antre`, lalu set Online lagi dan
   reload. Grup itu mesti ikut tersimpan di node (antrean dikirim ulang), dan key
   `dchatv2.groupsync.*` kosong lagi.

### Nomor 2 — admin grup

Ter-push di `0b1457f`, belum diuji di browser.

- `lib/groupsys.js`: jenis pesan sistem `create`, `promote`, `demote`, dan `foldMembership`
  (hitung ulang anggota dan admin dari log, termasuk pengalihan admin ke anggota terlama).
  `applySys` untuk grup lama sekarang mengabaikan jenis selain `add`/`remove`; tanpa itu, pesan
  `promote` di grup lama akan terbaca sebagai "keluarkan".
- `lib/groups.js`: grup baru punya `admins: [pembuat]`, plus `patchGroup`, `isAdminMode`, dan
  `canManage`. `lib/invites.js` membawa `admins`.
- Store grup: `createGroup` menulis `sys.create` sesudah kunci grup terdaftar. `applyLog`
  menggantikan penerapan pesan sistem satu per satu untuk grup ber-admin. Tambah, keluarkan,
  dan rotasi kunci dicek ke `canManage`. Ada aksi baru `setAdmin`. Undangan untuk grup yang sudah
  dikenal ditolak kalau bukan dari admin. Pesan `sys.remove` sekarang ditulis **sebelum** kunci
  dirotasi, supaya anggota yang dikeluarkan bisa membacanya dan tahu ia bukan anggota lagi.
- Backend: kolom `admins` (migration `2026_11_20_130000`), ikut divalidasi dan dikirim balik.
- UI: label "Admin" di panel anggota; tombol jadikan/cabut admin, keluarkan, tambah anggota, dan
  kirim ulang undangan hanya muncul untuk admin (atau semua anggota di grup lama). Grup yang kita
  sudah dikeluarkan darinya menampilkan pemberitahuan sebagai ganti composer.
- Test: 10 test baru di `groupsys.test.js`, 5 di `groupsync.test.js`, 1 di `GroupStoreTest.php`.
  Seluruh test JS DChat (146) lulus, build bersih, CommentConvention dan pint lulus.
- Yang belum: keluar grup sendiri (`sys.leave`) masuk nomor 4.

Cara uji (butuh minimal dua node, idealnya tiga, semuanya versi baru):

1. Node A membuat grup `Uji Grup Admin` dengan B dan C. Panel anggota di A menulis "Kamu admin grup
   ini". Di B dan C, label "Admin" muncul di samping A, dan tombol tambah/keluarkan tidak ada.
2. A menjadikan B admin. Di C, B ikut berlabel "Admin". B sekarang bisa menambah anggota.
3. B mengeluarkan C. C melihat pesan "B mengeluarkan kamu" dan composer-nya diganti
   pemberitahuan. A menerima kunci baru dari B.
4. Grup lama (dibuat sebelum perubahan ini) tetap bisa diatur semua anggota, seperti sebelumnya.

### Nomor 4 — keluar grup, ganti nama, ganti foto

- `lib/groupsys.js`: pesan sistem `leave`, `rename {title}`, dan `avatar {image}`. Ketiganya boleh
  dari anggota mana pun. `foldMembership` juga mengembalikan nama dan foto terbaru, plus daftar
  yang keluar.
- Store grup: `leaveGroup`, `renameGroup`, dan `setPhoto`. Rotasi kunci sesudah ada yang keluar
  dikerjakan oleh **admin paling lama saja**, bukan "admin pertama yang melihat" seperti di
  rancangan §4. Kalau dua admin merotasi bersamaan, keduanya membuat kunci berbeda di epoch yang
  sama, dan anggota lain menolak salah satunya, jadi grup terbelah. Pemicunya pesan `leave` yang
  lebih baru dari `keyRotatedAt` grup (kolom baru `key_rotated_ms` di node).
- Foto: `lib/avatar.js` memotong persegi 256×256 JPEG, maks. 64 KB (rancangan menyebut 32 KB;
  batasnya dilonggarkan supaya foto berdetail tidak ditolak). Foto disimpan di pesan sistem itu
  sendiri, bukan di key `meta:avatar`: hasilnya sama, dan tidak perlu jalur baca baru di riwayat.
- UI: tombol "Ganti nama grup", "Ganti foto grup", dan "Keluar dari grup" di panel anggota;
  dialog `RenameGroupDialog`; komponen `GroupAvatar` di sidebar dan header. "Hapus grup" mengirim
  pesan keluar dulu kalau masih anggota.
- Backend: migration `2026_11_20_140000` (kolom `avatar` dan `key_rotated_ms`), foto divalidasi
  harus data URL gambar.
- Grup lama (tanpa admin) bisa keluar, ganti nama, dan ganti foto, tapi kuncinya tidak dirotasi
  otomatis sesudah ada yang keluar.

### Nomor 3 — mailbox grup

- Pengirim: `carryGroup` mengirim tipe mailbox `gmsg` ke anggota yang tidak terlihat terhubung,
  lalu 30 detik kemudian ke anggota yang belum punya receipt. Pesan sistem dikirim sekali.
- Penerima: `Listeners/GroupMailboxFoldListener.php` di paket DChat. Berbeda dari rancangan §3,
  browser **tidak** ikut melipat: event mailbox di browser tidak membawa `sender`, jadi browser
  tidak bisa memastikan pengirim = penulis. Browser tetap menerima pesannya lewat event `change`
  doc sesudah server menulisnya.
- Core: `P2pService::setDocKeyHex` (melempar kalau gagal). Rancangan §1 menaruh pendaftaran kunci
  di nomor 1; sekarang dikerjakan di sini karena listener ini satu-satunya pemakainya.
- Test: `GroupMailboxFoldTest.php` (7 test) — urutan kunci, pengirim palsu, bukan anggota, grup
  tak dikenal, `msg` 1:1 tidak disentuh, gagal daftar kunci tidak menulis, bentuk value sistem dan
  file.

### Hasil cek gabungan

Test JS DChat 150 lulus. Test PHP DChat 49 lulus; satu yang gagal (`NodeCapabilitiesTest`, `sh`
tidak ada di Windows) sudah gagal sebelum pekerjaan ini. Build bersih, CommentConvention lulus,
pint lulus untuk file DChat. `app/Services/P2pService.php` memang sudah tidak lolos pint sebelum
perubahan ini; tambahannya sendiri bersih.

### Cara uji gabungan (semua node versi baru)

Jalankan di tiap node: `git pull`, `php artisan migrate`, `npm run build`, lalu pastikan
`php artisan p2p:listen` hidup. Lalu ikuti cara uji nomor 1 dan 2 di atas, ditambah:

1. **Ganti nama dan foto.** Anggota biasa mengganti nama jadi `Uji Grup Nama` dan foto grup. Semua
   node melihat nama dan foto baru, plus pesan sistemnya.
2. **Keluar.** C keluar. C masih bisa membaca riwayat, composer-nya diganti pemberitahuan. Admin
   paling lama (A) otomatis merotasi kunci; B menerima kunci baru dari A.
3. **Mailbox.** Tutup DChat dan matikan daemon di B. A mengirim pesan `Uji pesan mailbox`, lalu
   A menutup DChat dan mematikan daemonnya. Nyalakan daemon dan `p2p:listen` B tanpa membuka tab,
   tunggu sebentar, lalu buka DChat di B. Pesan dari A mesti sudah ada.
