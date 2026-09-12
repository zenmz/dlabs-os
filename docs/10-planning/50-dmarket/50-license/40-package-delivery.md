# Package Release, Delivery, dan Install

> Bagian dari klaster [`README.md`](../README.md). Lisensi memberi hak pakai;
> package release memastikan bytes yang dipasang memang keluaran publisher.

## Scope

- Core DLabsOS sudah ada saat instalasi; DMarket v1 tidak mendesain core updater.
- Plugin/widget premium didistribusikan sebagai artifact hasil `plugin:pack` /
  `widget:pack`.
- Artifact dapat dibawa siapa saja/mirror mana saja, tetapi hanya release
  publisher-signed yang boleh di-install.

## `PackageRelease`

```text
PackageRelease {
  schema_version,
  network_id,
  release_id,
  product_id: "plugin:{slug}" | "widget:{slug}",
  package_version,
  artifact_sha256,
  artifact_size,
  artifact_format: "dlabsos-plugin-zip" | "dlabsos-widget-zip",
  platform: "any" | "darwin-arm64" | "windows-x64" | "linux-x64",
  compatibility: { min_kernel, max_kernel | null },
  manifest_sha256,
  source_protection: "none" | "dlabs-php-loader-v1",
  published_at,
  release_signer_cert_id,
  signature,
}
```

Metadata masuk `MarketStore` content-addressed. Release tidak dihapus; bila
bermasalah, publisher membuat `PackageWithdrawal{release_id,reason,signature}`.

## Key separation

- Root council menerbitkan `ReleaseSignerCert`.
- Release key berbeda dari root, operational seller, reseller, CI transport,
  dan P2P endpoint key.
- Reseller hanya meneruskan release metadata + artifact bytes; ia tidak dapat
  mengganti hash/version tanpa signature gagal.
- Default prototype: release signing manual setelah build reproducibility/hash
  review; otomatisasi CI signing ditunda sampai secret boundary matang.

## Delivery setelah approve

Setelah license event dibuat:

1. seller memilih release compatible terbaru;
2. mengirim `LicenseBundle` lewat mailbox;
3. ~~mengirim artifact lewat existing P2P blob direct saat kedua peer online~~
   → **BUYER YANG MENARIK** (lihat "Koreksi arah transfer" di bawah);
4. buyer menyimpan blob content-addressed;
5. DMarket verify `sha256`, PackageRelease signature/cert, manifest hash,
   product id, platform, compatibility;
6. buyer konfirmasi install;
7. DSystem/package installer menjalankan install transaction existing.

Artifact besar **tidak** dititipkan ke relay message store v1. Bila transfer
putus/vendor offline, delivery resume saat ada source peer online.

### Status implementasi (2026-08-06)

Jalur byte **sudah dibangun**, nol baris Rust — kernel blob yang ada dipakai apa
adanya:

| Bagian | Kelas | Catatan |
|---|---|---|
| Wrapper kernel | `P2pService::blobSend/blobPull/blobHas/blobPath` | `POST /blobs`, `POST /blobs/pull`; `config('p2p.blob_dir')` satu-satunya tempat PHP tahu layout blob store |
| Penerbit menyediakan byte | `ArtifactStore::materializeToBlobStore()` | hardlink ke blob store daemon **sebelum** broadcast metadata; `ArtifactStore` tetap sumber kebenaran (blob store bisa terhapus `daemon:sync --purge`) |
| Fakta byte | `App\Plugins\DMarket\Package\ArtifactInspector` | dipakai BERSAMA penerbit & penerima supaya `artifact_hash`/`manifest_hash` tak pernah beda karena beda cara baca |
| Verifikasi byte | `App\Plugins\DMarket\Package\ArtifactVerifier` | hash, ukuran, manifest_hash, product_id, platform, min/max kernel, withdrawn |
| Pengambilan | `App\Plugins\DMarket\Package\ArtifactFetcher` | lokal → peer eksplisit → mirror; file manual yang salah **berhenti**, tak diam-diam beralih ke jaringan |
| Mirror | `App\Plugins\DMarket\Package\MirrorDirectory` | doc CRDT `dlabsos-dmarket-mirror-v1`, kunci `artifact:{hash}:{endpoint}` (doc kernel LWW datar — kunci tanpa endpoint akan saling menimpa) |
| Install | `App\Support\PackageInstaller` + `PluginPackager::import()` | di `Support/`, bukan `Licensing/`: core licensing wajib jalan tanpa kode plugin ter-load |
| CLI | `package:fetch`, `package:install`, `package:mirror` | |

Batas yang diwarisi kernel: **64 MB** per artifact (`MAX_BLOB`) dan **tak ada
resume** — transfer putus berarti tarik ulang dari awal.

Terbukti nyata (bukan simulasi): dua `p2pd` lokal terpisah, byte ditarik node B
dari node A lewat `blobPull` sungguhan, lolos verifikasi; kontra-uji metadata
yang mengklaim hash berbeda ditolak.

### Koreksi arah transfer + pemicu otomatis (2026-08-07)

Langkah 3 di atas semula menulis penjual **mendorong** byte (`blobSend`). Yang
dibangun justru sebaliknya — **buyer menarik** — dan itu keputusan sadar:

- `ArtifactFetcher` sudah punya urutan sumber (lokal → peer penjual → mirror)
  dengan verifikasi seragam; push hanya punya satu sumber dan satu kesempatan.
- Pihak yang berkepentingan mencoba lagi adalah buyer. Kalau penjual yang
  mendorong, buyer yang kebetulan offline saat approve tak punya cara meminta
  ulang selain menunggu penjual berinisiatif.
- Push memaksa penjual memuat hingga 64 MB ke memori untuk setiap order.

`blobSend()` karena itu tetap tak terpakai untuk artifact; ia hanya jalur DChat.

| Bagian | Kelas | Catatan |
|---|---|---|
| Pemicu | `DMarketOrderMailboxListener::onApproved()` | sesudah `ingestApproved()`, **dispatch job** — byte tak pernah ditarik di dalam listener, yang hidup di koneksi SSE `p2p:listen` |
| Job | `App\Jobs\FetchPurchasedArtifactJob` | queue `database`; idempoten (byte lokal yang lolos verifikasi tak ditarik ulang) |
| Pemilih + pencatat | `App\Plugins\DMarket\Package\PackageDeliveryService` | pilih release terbaru yang installable, tarik dari endpoint penjual, catat hasilnya |
| Catatan pengiriman | `App\Plugins\DMarket\Package\PackageDelivery` | disimpan di `dmarket_orders.fulfillment_json` key `package` |
| UI buyer | `DMarketPackageController` + `plugins/DMarket/frontend/components/packages/` | daftar per entitlement aktif, panel verifikasi, install + antre rebuild |

**Status order tidak bertambah.** Dokumen ini sempat menyebut
`license_delivered`/`package_pending`; string itu tak pernah ada di mesin status
mana pun dan sengaja tidak ditambahkan. Alasannya: order SELESAI begitu lisensi
terkirim — itu yang dibayar — sedangkan byte artifact boleh menyusul kapan saja
tanpa mengubah keabsahan transaksi. Keadaan byte hidup di `fulfillment_json`,
bukan di status order.

**Yang TIDAK dibangun di layar pemasangan paket**: tombol `[Jeda]`/`[Batal]` dan
progress persen. Kernel blob tak punya resume dan
`POST /blobs/pull` adalah satu panggilan blocking tanpa progress per-permintaan —
tombol jeda yang tak benar-benar menjeda lebih menyesatkan daripada tak ada.
UI menampilkan `menunggu byte / byte siap / ditolak` + daftar sumber yang dicoba.

### Rantai penuh terbukti + dua temuan (2026-08-07)

Uji jalur nyata G7b, dua `p2pd` berdatabase & ber-identitas terpisah: root ceremony
2-of-2 → cert operational + release signer → produk `plugin:dhalo` + offer → paket
diterbitkan → **pembeli memesan, membayar, penjual approve** → `LicenseBundle` tiba →
entitlement `active` → byte ditarik sendiri oleh job → dipasang lewat **API tab
Paket** (bukan CLI) → `GET /api/licenses/decision/plugin:dhalo` menjawab
`allowed: true`, sementara node yang tak membeli menjawab `absent`. Kontra-uji: byte
di blob store diutak-atik → install ditolak `sha256 byte tak cocok`. Ini pertama
kalinya sebuah pembelian di project ini berujung pada plugin yang benar-benar
terpasang dan terbuka.

Dua hal yang hanya muncul karena dijalankan sungguhan:

1. **`catalog:catch-up` membuang amplop paket diam-diam** — ia hanya mengenali
   `CatalogWireCodec`, padahal `PackageRelease`/`PackageWithdrawal` lewat di feed
   yang sama. Akibatnya node yang mati saat sebuah release diterbitkan tak punya
   cara menyusulnya, dan — jauh lebih berbahaya — bisa **melewatkan penarikan**,
   sehingga release yang sudah ditarik penerbit tetap terlihat installable di situ.
   Sudah diperbaiki: routing catch-up kini sama persis dengan
   `CatalogFeedIngestListener`, dikunci test.
2. **Pencabutan lisensi tidak menutup gerbang dengan sendirinya.** `license:revoke`
   masuk ke feed dan diterima node pembeli sebagai `IssuerEvent` valid, tapi
   entitlement di sana **tetap `active`** — cache entitlement hanya di-fold ulang
   saat `LicenseBundle` tiba lewat mailbox. Artinya pencabutan bergantung pada
   penjual aktif mengirim ulang bundle; kalau tidak, lisensi yang dicabut tetap
   terbuka di sisi pembeli tanpa batas waktu. **Sudah diperbaiki** (ADR-361) —
   lihat §"Pencabutan ditegakkan dari feed publik" di bawah.

### Pencabutan ditegakkan dari feed publik

Yang membuat perbaikannya sempit: **event publik pencabutan sudah memuat
segalanya yang dibutuhkan.** `IssuerEvent` ber-`action=revoke` membawa
`replaces_commitment` yang menunjuk commitment payload yang memang dipegang
pembeli, dan seluruh event itu sudah lolos `ChainVerifier` seperti event lain.
Yang benar-benar hanya ada di payload privat adalah `reason_code`.

Privasinya tidak ikut gugur: `commitment_salt` acak per payload membuat
`replaces_commitment` tak dapat ditautkan ke lisensi siapa pun oleh pihak yang
tidak memegang payload-nya. Hanya pembeli yang bisa mengenali bahwa pencabutan
itu miliknya.

Tiga hal yang dijaga uji dan sudah dibuktikan bisa memerah lewat sabotase
(`tests/Unit/Licensing/PublicRevocationFoldTest.php`,
`tests/Feature/Licensing/RevocationClosesGateFromFeedTest.php`):

- **Hanya `revoke` yang dibaca dari entri tanpa payload** (ADR-362). Renew tanpa
  payload tidak memperpanjang masa berlaku — posisi rantai maju melewatinya,
  syarat lisensi tidak ikut maju.
- **Rantai publik disusuri melewati event yang payload-nya tak dimiliki**, supaya
  pencabutan di belakang sebuah renew yang bundle-nya tak pernah tiba tetap
  tertaut. Satu langkah tidak cukup: penyusuran mundur berhenti hanya saat
  menyentuh commitment yang ada di vault.
- **Pencabutan lisensi orang lain di feed yang sama tak menyentuh lisensi node
  ini** — isolasinya datang dari commitment ber-salt, bukan dari penyaringan
  `license_id`.

Entitlement yang dicabut dari feed saja memakai `reason_code`
`revoked-feed-only`; begitu payload privatnya menyusul, alasan sebenarnya
menang atas sentinel itu.

### Putaran retry & perilaku di dekat batas 64 MB (2026-08-09)

Dua hal yang sebelumnya cuma dikunci test akhirnya dijalankan sungguhan di harness
lintas-host. Yang perlu diketahui saat membaca dokumen ini:

- **Retry bekerja seperti tertulis.** Percobaan 1 & 2 gagal `retryable` (penjual tak
  terjangkau, dial timeout 15 detik), mundur 60 lalu 300 detik, percobaan 3 berhasil
  begitu penjual kembali — tanpa satu pun perintah di sisi pembeli.
- **Balapan "matikan penjual tepat sesudah approve" tak bisa dimenangkan dari luar**:
  byte 938 byte sampai dalam 7 detik. Menguji jalur retry menuntut penundaan yang
  disengaja di sisi pembeli (membekukan worker antrean), bukan berharap pada timing.
- **Ukuran**: 60,8 MB lewat utuh; 73 MB ditolak kernel dengan bersih (HTTP 400, tanpa
  berkas parsial). Publish kini **menolak di hulu** artifact di atas `MAX_BLOB` —
  sebelumnya ia bisa ditandatangani & disiarkan lalu mustahil ditarik siapa pun,
  sehingga kegagalannya muncul di pihak yang tak bisa memperbaikinya.
- **Kematian di TENGAH tarikan** dulu tak meninggalkan jejak apa pun di
  `fulfillment_json` dan membunuh job lewat `database is locked`. Catatan `pending`
  sekarang ditulis sebelum tarikan dimulai, dan `busy_timeout` SQLite dinaikkan jadi
  30 detik — relevan ke instalasi nyata, bukan cuma harness.

## Mirror dan availability

Package availability bukan license verification:

- admin/reseller wajib menyimpan artifact yang mereka jual;
- buyer yang sudah punya artifact boleh opt-in menjadi mirror cache;
- mirror discovery mengiklankan hanya `(artifact_sha256, size)`;
- buyer dapat memakai HTTPS/manual file/P2P mirror mana pun;
- bytes selalu untrusted sampai hash+signature verify;
- existing installed product + license tetap jalan kalau semua mirror offline.

V1 tidak menjanjikan permanent decentralized package availability. Minimal dua
mirror per active release adalah operational gate closed pilot.

## License vs install

- Package boleh di-download/prefetch sebelum beli; runtime tetap gated.
- License tanpa package tetap valid tetapi produk belum bisa dipakai.
- Package tanpa license dapat ter-install hanya bila policy mengizinkan trial;
  kalau tidak, install boleh selesai tetapi loader menampilkan LicenseGate.
- Upgrade package tidak perlu license baru selama `product_id` sama dan
  entitlement masih aktif.
- Product id di manifest wajib sama dengan PackageRelease dan entitlement.

## Install safety

- Zip path traversal/symlink escape ditolak.
- Install staging + atomic rename/rollback.
- Existing version dibackup sesuai policy installer.
- Provision script ditampilkan sebagai privileged action dan hanya berjalan
  setelah signature verify.
- Manifest `compat.min_kernel/max_kernel` dicek sebelum perubahan filesystem.
- PackageWithdrawal memblok install baru; tidak otomatis menghapus versi yang
  sudah terpasang tanpa explicit security policy.

## Source loader

[`.dlabs/php-source-loader/`](../../../../.dlabs/php-source-loader/README.md) dapat menghasilkan
file PHP terlindungi di dalam artifact. `PackageRelease` tetap menandatangani
hash ZIP final. Source protection tidak mengganti signature supply-chain dan
tidak otomatis menyelesaikan decrypt-key delivery. **Catatan (2026-07-29)**:
integrasi package/plugin loader ini sengaja dikunci — lihat
[`.dlabs/php-source-loader/docs/90-roadmap-locked.md`](../../../../.dlabs/php-source-loader/docs/90-roadmap-locked.md).

## Failure/idempotency

- Blob hash sama → reuse cache, tidak transfer ulang.
- License delivered tetapi artifact gagal → order status `license_delivered /
  package_pending`, bukan issue ulang.
- Artifact delivered tetapi LicenseBundle gagal → package tetap inert/gated.
- Install crash → rollback staging; license/event tidak berubah.
- Resend PackageRelease/LicenseBundle/blob selalu idempoten berdasarkan hash/id.
