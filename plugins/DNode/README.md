# Plugin: DNode (`dnode`)

**Tawarkan paket terpasang ke node DLabsOS lain lewat percakapan, dan biarkan orang di
sana memutuskan tiap kiriman.** README ini = **dokumen paket** (ikut `plugin:pack`).
Kontrak platform plugin ada di
[`docs/00-reference/50-workspace/10-plugins.md`](../../docs/00-reference/50-workspace/10-plugins.md);
kontrak pipa mailbox/blob di
[`70-p2p/40-mailbox.md`](../../docs/00-reference/50-workspace/70-p2p/40-mailbox.md) &
[`10-transport-api.md`](../../docs/00-reference/50-workspace/70-p2p/10-transport-api.md).

`"protected": true` — DNode **wajib** ikut image core: ia pihak yang menerima kiriman,
jadi node tanpa DNode tak bisa dikirimi apa pun.

`"headless": true` — paket ini **tak punya window sendiri**. Yang dipunyainya dua
potongan UI yang dipinjamkan ke percakapan DChat lewat kontrak kartu kernel (ADR-035):
kartu tawaran di dalam pesan, dan tombol "Kirim paket" di header percakapan.

## Kenapa ada

Satu pemilik, beberapa node. Node core di Docker/VPS tak punya orang di depannya, dan
platform ini sengaja tanpa akun (ADR-001) — jadi "siapa boleh memasang paket di sini"
tak bisa dijawab dengan login. Yang tersedia adalah **akses ke node itu sendiri**: siapa
yang bisa membuka desktopnya boleh memutuskan apa yang terpasang di sana.

## Keputusan diambil per kiriman, bukan sekali untuk selamanya

Tak ada konsep "pengelola". Yang masuk lewat mailbox paling jauh melahirkan baris
`dnode_jobs` berstatus `offered`; yang menggerakkannya cuma tombol di kartu percakapan
mesin itu (ADR-025).

Kartunya menyebut apa yang akan terjadi — nama, versi, ukuran, dan **versi terpasang yang
akan ditimpa**. Menimpa paket terpasang bukan operasi yang sama dengan memasang baru: ia
mengganti kode yang mesin ini sudah percayai, jadi tombolnya berbunyi "Ganti" dan
konfirmasinya menuntut slug paket itu diketik.

Satu pengecualian, dan ia hanya bisa dinyalakan **dari mesin itu sendiri**:
`dnode_auto_senders`. Endpoint yang ada di sana kirimannya dipasang tanpa ditanya. Ada
karena node tanpa layar tak punya siapa pun untuk mengklik — dan node yang terkunci
justru yang paling butuh dikirimi paket perbaikan.

```bash
php artisan dnode:auto-accept              # daftar pengirim tepercaya
php artisan dnode:auto-accept {endpoint}   # nyalakan
php artisan dnode:auto-accept {endpoint} --remove
```

Plafon tawaran menganggur: **3 per pengirim, 20 total**, kedaluwarsa **7 hari**. Yang
lewat plafon maupun yang kedaluwarsa **dibalas alasannya**, bukan dibuang diam-diam —
pengirim yang tak dikabari menggantung di `offered` selamanya.

## Byte tak berpindah sebelum tawarannya diterima

Empat langkah, dan byte bergerak di langkah ketiga:

```
install-request (metadata + sha256)  →  install-accept  →  install-ready (byte sudah didorong)  →  install-result
```

Sampai diterima, zip menunggu di disk pengirim (`storage/app/dnode/offers/`). Ini bukan
kerapian: `POST /blobs` di daemon menulis salinan lokal **lalu** streaming ke peer, jadi
mendorong byte bersamaan dengan tawaran berarti 64 MB mendarat sebelum ada keputusan apa
pun — dan blob yang dipin kebal TTL maupun LRU (`daemons/p2p/src/blob_store.rs`).

Hash artefak baru didaftarkan ke `PinnedBlobRegistry` (`Support/PushedBlobs.php`) sesudah
byte benar-benar ada di blob store, yaitu state `sent`/`installing`. Pin dilepas begitu
kiriman berhenti bergerak; melepasnya tidak menghapus byte.

Plafon 64 MB **tanpa resume** — paket yang lebih besar ditolak di muka dengan angkanya
disebut.

## Prasyarat: kedua node sudah saling jadi kontak

Gerbang mailbox kernel adalah `ContactStore::is_known(wire.sender)` **di penerima**, dan
`POST /mailbox/send` menuntut `enc_pubkey` penerima sudah diketahui pengirim. Jadi
menawarkan paket hanya mungkin kalau **kedua** node sudah saling tercatat di direktori
kontak — yang praktisnya sudah terpenuhi kalau Anda bisa mengajaknya chat, karena DChat
menulis ke direktori yang sama.

Yang membangunnya: LAN mDNS, presence cache, atau bootstrap direktori global. Gejala
kalau belum: tawarannya tak pernah sampai — node tujuan menolaknya di kernel, sebelum
Laravel melihatnya. Periksa dengan `GET /crdt/contacts` di kedua daemon dan pastikan
`enc_pubkey` lawan **terisi**, bukan `null`.

Konsekuensi praktis di harness Docker: `docker compose down -v` membuang identitas node
sekaligus direktori kontaknya.

## Protokol mailbox (`app = dnode`)

Seluruh definisinya di `Support/DNodeMailbox.php`. Rust tak pernah tahu arti apa pun di
sini (ADR-201).

| `type` | Arah | Efek di penerima |
|---|---|---|
| `install-request` | penawar → node | baris `dnode_jobs` berstatus `offered`; **tak** ada yang dipasang |
| `install-accept` | node → penawar | penawar mendorong byte, lalu mengabari `install-ready` |
| `install-decline` | node → penawar | kiriman ditandai `declined`, artefaknya dibuang dari disk |
| `install-ready` | penawar → node | hanya untuk kiriman yang SUDAH `accepted` di sini ⇒ antre `InstallPushedPackageJob` |
| `install-result` | node → penawar | keadaan job bergerak; pin blob dilepas saat tuntas |

`id` mailbox unik per **peristiwa**, bukan per entitas — semuanya disandarkan pada
`job_id` yang lahir baru tiap tawaran, sebab dedupe kernel `(app,id)` membuang peristiwa
kedua tanpa galat di kedua sisi kalau id-nya sama.

**`sender` frame adalah buktinya, bukan klaim.** `verify_signature` di kernel
memverifikasi tanda tangan terhadap `wire.sender` sebagai public key, dan jalur proxy
menolak `from != wire.sender`. Seluruh pencocokan di sini bersandar pada field itu —
bukan pada nilai di dalam payload, yang bisa diisi apa saja.

`install-ready` yang datang untuk kiriman yang belum diterima di mesin ini **diabaikan**;
tanpa itu ia jadi jalan pintas yang melewati keputusannya.

Peer versi lama yang masih mengirim `adopt-request` **dibalas penolakan eksplisit**, bukan
didiamkan — yang diam membuatnya menunggu jawaban yang tak akan pernah datang.

## Pemasangan memakai jalur install yang sama

`InstallPushedPackageJob` → `PluginPackager::import()` → `RebuildAssetsJob`. Persis jalur
`plugin:install`/DSystem, jadi guard traversal/symlink, pengikatan folder-ke-slug, cek
`compat.min_kernel`, staging + rollback, dan seluruh perbaikan keamanan di sana otomatis
berlaku untuk paket yang datang dari node lain. **Tidak ada jalur install kedua.**

Job, bukan inline di listener: listener hidup di dalam koneksi SSE `p2p:listen`, dan satu
tarikan blob bisa 30 detik per operasi baca — menahannya menunda SEMUA frame mailbox
lain, termasuk chat dan order milik paket lain.

Yang ditolak, dan kenapa:

- **Menimpa paket `"protected": true`** — dibaca dari manifest **terpasang**, bukan dari
  manifest di dalam zip: flag di zip dikuasai pengirim, jadi kiriman ber-slug `dchat`
  yang menghilangkan flag itu akan lolos cek yang membaca dirinya sendiri.
- **`slug` manifest ≠ yang dikabarkan** — kabar dan byte harus menyebut hal yang sama.
- **sha256 tak cocok** — diperiksa ulang tepat sebelum zip dibuka, walau kernel sudah
  memverifikasinya saat menyimpan: jeda antara "tersimpan" dan "dibuka" adalah jendela di
  mana berkas bisa berubah, dan biayanya cuma satu hash.
- **Paket ber-daemon di node tanpa runner** — akan terpasang mulus dan daemonnya tak
  pernah menyala; "berhasil" yang tak ada artinya.
- **Paket ber-frontend di node tanpa npm** — bundle-nya tak akan pernah terbentuk dan
  window-nya terbuka kosong.

Dua yang terakhir diperiksa **di penerima**, bukan di penawar: sesudah izin tahan lama
dicabut, penawar tak lagi punya data terpercaya tentang mesin tujuan.

## Kemampuan node dilaporkan, bukan ditebak

`Support/NodeCapabilities.php`: `kernel_version`, `frontend_build` (ada `npm`),
`daemon_runner` (`Runner::terpasang()` atau ada `launchctl`), `os`. Dibacakan lewat
`GET /self` dan dipakai penerima untuk menolak paket yang tak akan berfungsi di sana. Di
image core Docker `frontend_build` `true` — lihat
[`70-docker-test-harness.md`](../../docs/00-reference/70-docker-test-harness.md) —
sementara `daemon_runner` `false`: daemon di sana dijalankan Supervisor dari konfigurasi
yang ikut image, dan `daemon:sync` tak punya jalan masuk ke situ.

## Endpoint

Prefix `api/plugins/dnode` (`VerifyBrowserOrigin`; tak ada route-model binding, jadi
`SubstituteBindings` tak dipasang).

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
katalognya `lang/{en,id}/errors.php`, dicerminkan ke `frontend/lang/*.json` supaya klien
bisa menerjemahkan ulang kalau locale-nya beda dari locale server.

## Kartu di percakapan

Manifest menyatakan apa yang disumbangkan:

```json
"cards": ["package-offer"],
"threadActions": ["send-package"]
```

`frontend/main.js` mengekspor `mountCard`/`unmountCard` dan
`mountThreadAction`/`unmountThreadAction` — tak ada `mount`/`unmount` window sama sekali.
Kernel (`resources/js/kernel/desktop/cardLoader.js`) yang memvalidasi `kind`, menjalankan
gerbang lisensi paket ini, dan me-mount-nya; DChat cuma menyediakan tempatnya dan tak
pernah tahu apa isinya (ADR-035).

Yang mengalir di dalam pesan cuma **pointer** `{kind, ref}`. Isi kartunya dibaca dari
`GET /jobs/{ref}` di mesin masing-masing — nilai di doc CRDT ditulis peer, jadi ia klaim,
bukan bukti.

## Batas yang berlaku

- **Tak ada jaminan waktu.** Mailbox at-least-once; node yang mati menerima kirimannya
  saat hidup lagi.
- **Penawar harus online saat tawarannya diterima.** Byte baru didorong pada saat itu.
- **Pemasangan menuntut rebuild aset di node tujuan.** `RebuildAssetsJob` memanggil
  `npm run build` + `octane:reload` di sana; window paket baru muncul sesudah halaman
  dimuat ulang.
- **Alasan kegagalan menyeberang sebagai teks, bukan sebagai kunci.** `install-result`
  membawa `reason` yang sudah diterjemahkan di node yang memproduksinya — jadi ia memakai
  locale node itu, bukan locale layar yang membacanya.
- **Kegagalan pemrosesan tak menahan ack.** `p2p:listen` meng-ack sesudah `event()` tak
  melempar, dan listener ini menelan galatnya sendiri supaya satu frame rusak tak
  menjatuhkan koneksi SSE — jadi keadaan sebenarnya tinggal di `dnode_jobs`, bukan di
  inbox daemon.

## Uji

```bash
php artisan test plugins/DNode/Tests
```
