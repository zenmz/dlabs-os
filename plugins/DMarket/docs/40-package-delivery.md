# Pengiriman paket: modul, jalur byte, dan arah transfer

Dua modul `App\Plugins\DMarket\*` yang berdiri di atas rantai kepercayaan core
(`Cert/` + `Verifier/` di [`docs/00-reference/60-licensing/`](../../../docs/00-reference/60-licensing/README.md)).
Core menjamin **entitlement**; paket ini yang memindahkan **byte**-nya — dan keduanya sengaja
terpisah: artifact yang sampai tanpa entitlement valid tetap inert.

## Modul

- **`Catalog/` — apa yang dijual:** `ProductDefinition`, `VendorOffer`, `CatalogVerifier`,
  `CatalogIngestPipeline`, `MarketStore`, `CatalogTopic`, `CatalogWireCodec` — dibahas
  tuntas di [`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md).
- **`Package/` — byte-nya:** `PackageRelease` (`artifact_format`, `platform`, `compatibility`, `manifest_hash`,
  `source_protection`), `PackageWithdrawal`, `PackageVerifier`,
  `PackageIngestPipeline`, `PackageStore` (`installableReleases()` menyaring yang
  ditarik + platform tak cocok), `ArtifactFetcher`/`ArtifactVerifier`/
  `ArtifactInspector`, `MirrorDirectory`, `PackageDeliveryService`,
  `PackageInstaller`.

### Jalur byte

Jalur byte memakai kernel blob apa adanya, tanpa satu baris Rust:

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

### Arah transfer: buyer menarik, penjual tidak mendorong

Byte ditarik pembeli, bukan didorong penjual:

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
