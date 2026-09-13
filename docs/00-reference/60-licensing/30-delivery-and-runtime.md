# Package release, delivery, dan penegakan runtime


## Package release, delivery, dan install


### Scope

- Core DLabsOS sudah ada saat instalasi; DMarket v1 tidak mendesain core updater.
- Plugin/widget premium didistribusikan sebagai artifact hasil `plugin:pack` /
  `widget:pack`.
- Artifact dapat dibawa siapa saja/mirror mana saja, tetapi hanya release
  publisher-signed yang boleh di-install.

### `PackageRelease`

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

### Key separation

- Root council menerbitkan `ReleaseSignerCert`.
- Release key berbeda dari root, operational seller, reseller, CI transport,
  dan P2P endpoint key.
- Reseller hanya meneruskan release metadata + artifact bytes; ia tidak dapat
  mengganti hash/version tanpa signature gagal.
- Default prototype: release signing manual setelah build reproducibility/hash
  review; otomatisasi CI signing ditunda sampai secret boundary matang.

### Delivery setelah approve

Setelah license event dibuat:

1. seller memilih release compatible terbaru;
2. mengirim `LicenseBundle` lewat mailbox;
3. buyer menarik artifact-nya sendiri lewat blob P2P (lihat "Arah transfer" di
   bawah);
4. buyer menyimpan blob content-addressed;
5. DMarket verify `sha256`, PackageRelease signature/cert, manifest hash,
   product id, platform, compatibility;
6. buyer konfirmasi install;
7. DSystem/package installer menjalankan install transaction existing.

Artifact besar **tidak** dititipkan ke relay message store v1. Bila transfer
putus/vendor offline, delivery resume saat ada source peer online.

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

Tiga aturan yang dijaga `tests/Unit/Licensing/PublicRevocationFoldTest.php` dan
`tests/Feature/Licensing/RevocationClosesGateFromFeedTest.php`:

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

### Retry dan batas ukuran

- Tarikan yang gagal `retryable` (penjual tak terjangkau, dial timeout 15 detik)
  mundur 60 lalu 300 detik dan berhasil sendiri begitu penjual kembali — tanpa
  perintah apa pun di sisi pembeli.
- Artifact di atas `MAX_BLOB` (64 MB) **ditolak di hulu saat publish**. Tanpa itu
  ia bisa ditandatangani dan disiarkan, lalu mustahil ditarik siapa pun —
  kegagalannya muncul di pihak yang tak bisa memperbaikinya.
- Catatan `pending` ditulis ke `fulfillment_json` **sebelum** tarikan dimulai, dan
  `busy_timeout` SQLite 30 detik: proses yang mati di tengah tarikan tetap
  meninggalkan jejak, bukan job yang mati oleh `database is locked`.

### Mirror dan availability

Package availability bukan license verification:

- admin/reseller wajib menyimpan artifact yang mereka jual;
- buyer yang sudah punya artifact boleh opt-in menjadi mirror cache;
- mirror discovery mengiklankan hanya `(artifact_sha256, size)`;
- buyer dapat memakai HTTPS/manual file/P2P mirror mana pun;
- bytes selalu untrusted sampai hash+signature verify;
- existing installed product + license tetap jalan kalau semua mirror offline.

V1 tidak menjanjikan permanent decentralized package availability. Minimal dua
mirror per active release adalah operational gate closed pilot.

### License vs install

- Package boleh di-download/prefetch sebelum beli; runtime tetap gated.
- License tanpa package tetap valid tetapi produk belum bisa dipakai.
- Package tanpa license dapat ter-install hanya bila policy mengizinkan trial;
  kalau tidak, install boleh selesai tetapi loader menampilkan LicenseGate.
- Upgrade package tidak perlu license baru selama `product_id` sama dan
  entitlement masih aktif.
- Product id di manifest wajib sama dengan PackageRelease dan entitlement.

### Install safety

- Zip path traversal/symlink escape ditolak.
- Install staging + atomic rename/rollback.
- Existing version dibackup sesuai policy installer.
- Provision script ditampilkan sebagai privileged action dan hanya berjalan
  setelah signature verify.
- Manifest `compat.min_kernel/max_kernel` dicek sebelum perubahan filesystem.
- PackageWithdrawal memblok install baru; tidak otomatis menghapus versi yang
  sudah terpasang tanpa explicit security policy.

### Source loader

`.dlabs/php-source-loader/` dapat menghasilkan
file PHP terlindungi di dalam artifact. `PackageRelease` tetap menandatangani
hash ZIP final. Source protection tidak mengganti signature supply-chain dan
tidak otomatis menyelesaikan decrypt-key delivery. Integrasi package/plugin loader
ini sengaja dikunci — lihat
`.dlabs/php-source-loader/docs/90-roadmap-locked.md`.

### Failure/idempotency

- Blob hash sama → reuse cache, tidak transfer ulang.
- License delivered tetapi artifact gagal → keadaan byte hidup di
  `fulfillment_json`, bukan sebagai status order baru; lisensi tak diterbitkan ulang.
- Artifact delivered tetapi LicenseBundle gagal → package tetap inert/gated.
- Install crash → rollback staging; license/event tidak berubah.
- Resend PackageRelease/LicenseBundle/blob selalu idempoten berdasarkan hash/id.

## Penegakan runtime — `ctx.license`, gating manifest, dan trial


### Komponen

```mermaid
flowchart LR
    Store["LicenseStore<br/>forest + cert + entitlement cache"]
    PHP["App\\Licensing\\Runtime\\LicenseService<br/>verifier PHP, core"]
    JS["Kernel license client<br/>ctx.license"]
    Loader["Plugin/Widget Loader"]
    Route["Middleware RequireLicense"]
    UI["DMarket License Center"]

    Store --> PHP
    PHP --> JS
    JS --> Loader
    PHP --> Route
    PHP --> UI
```

Verifier adalah PHP murni di core, bukan daemon dengan HTTP API sendiri: Rust
tetap kernel buta-domain, dan satu implementasi verifikasi di core menghindari
drift antara JS, PHP, dan Rust. Frontend dan backend hanya mengonsumsi decision +
ringkasan bukti.

Bentuk decision entitlement:

```text
{
  product_id,
  status: "active" | "expired" | "revoked" | "missing"
        | "stale" | "quarantined" | "forked",
  kind,
  license_id,
  bound_node_pubkey,
  effective_expiry,
  issuer,
  verified_at,
  last_mesh_sync_at,
  reason_code,
}
```

### `ctx.license`

Kernel menyuntikkan ke plugin/widget:

```js
ctx.license.status(productId)
ctx.license.require(productId, { allowTrial: true })
ctx.license.onChange(productId, callback)
ctx.license.openMarket(productId)
```

`require()` mengembalikan decision object; bukan boolean mentah agar UI dapat
menjelaskan expired/revoked/offline/stale.

### Manifest extension

Plugin:

```json
{
  "slug": "example",
  "license": {
    "product_id": "plugin:example",
    "required": true,
    "trial": { "days": 14 }
  }
}
```

Widget sama, di `widgets/{Nama}/frontend/manifest.json`.

Field opsional; paket existing tanpa `license` tetap free. Product id wajib
cocok signed ProductDefinition. Packager/test harus menolak duplicate product id.

### Loader gating

Sebelum `loadPlugin()` / `loadWidget()` mengimpor bundle premium:

1. query local entitlement;
2. jika active/trial → mount;
3. jika missing/expired/revoked → mount core-owned LicenseGate screen, bukan
   source plugin;
4. tombol membuka DMarket pada product id terkait.

Ini mengurangi accidental bypass, tapi **bukan satu-satunya gate**.

### Backend gating

Premium route/action yang mengubah data atau menjalankan daemon WAJIB memakai
middleware/service check:

```text
RequireLicense("plugin:{slug}")
```

`LicenseService` membaca `LicenseStore` lokal dengan cache singkat. Bila statusnya
tak diketahui, fail-closed untuk aksi premium; rute health/recovery/DMarket tetap
tersedia.

Plugin code juga boleh memeriksa entitlement untuk feature-tier, tetapi
middleware core tetap boundary authoritative.

### Lisensi core dan bootstrap

Core tak boleh mengunci user keluar total karena DMarket/verifier justru diperlukan
untuk recovery. Tanpa lisensi core:

- desktop masuk **trial/restricted shell**;
- DMarket, DSystem license settings, P2P sync, import bundle, backup/restore,
  dan diagnosa tetap tersedia;
- premium plugin/widget tidak dibuka kecuali punya entitlement sendiri dan
  policy mengizinkan (default: core entitlement juga required);
- setelah trial habis, data user tidak dihapus — hanya operasi premium dikunci.

### Trial

Trial record lokal:

```text
TrialRecord {
  product_id,
  node_pubkey,
  started_at,
  last_seen_wall_clock,
  monotonic_elapsed_checkpoint,
  local_signature_by_node,
}
```

- Trial core default 14 hari; paket dapat menentukan 0–30 hari.
- Clock rollback besar memicu status `clock-suspicious`; trial dapat fail-closed.
- Reinstall/node identity baru dapat mereset trial — diterima sebagai batas DRM
  lunak v1, sama seperti user root dapat patch verifier.
- Error verifier tidak otomatis memulai trial baru.

### Subscription time

Tanpa server waktu pusat, verifier memakai:

1. UTC wall clock lokal;
2. max `issued_at` valid yang pernah dilihat;
3. `last_seen_wall_clock` tersimpan;
4. monotonic clock selama proses hidup.

Jika jam mundur melewati toleransi 5 menit dari high-water mark, status menjadi
`clock-suspicious`. User diminta memperbaiki jam/sync mesh. Ini deterrence dan
diagnostik, bukan trusted-time guarantee.

### Cache dan offline

- Verified bundle disimpan lokal; verifikasi fitur tidak membutuhkan vendor online.
- Lifetime active yang pernah verified boleh jalan offline dengan indikator
  freshness; revocation memang eventual.
- Subscription hanya jalan sampai local effective expiry.
- `last_mesh_sync_at` terlihat di UI.
- Aksi issuance privileged membutuhkan chain/governance freshness default ≤24 jam
  dan no fork/gap; buyer runtime tidak memakai syarat 24 jam ini.

### Integrasi source loader

Lisensi runtime dan source loader berbeda:

- `ctx.license`/middleware = policy entitlement;
- `.dlabs/php-source-loader/` = mengurangi pembacaan/
  redistribusi source PHP premium.

Loader tidak boleh menyimpan satu global decrypt key yang otomatis diberikan
hanya karena client-side boolean license; integrasi key delivery perlu desain
terpisah setelah verifier v1 stabil.
