# Licensing Engine (`app/Licensing/`)

Mesin lisensi DLabsOS: canonical encoding, rantai kepercayaan (root → cert →
event), fold entitlement, katalog & release bertanda tangan, dan gerbang runtime
yang menentukan sebuah plugin/widget boleh di-mount atau tidak.

Dokumen ini menjelaskan **keadaan yang berlaku**. Keputusan arsitektur beserta
alternatif yang ditolak tinggal di [`../../ADR.md`](../../ADR.md); desain rinci per
sub-topik ada di berkas tetangga di folder ini:
[`10-trust-chain.md`](10-trust-chain.md) (rantai, kunci, threat model),
[`20-license-chain.md`](20-license-chain.md) (chain, replikasi, reseller, lifecycle),
[`30-delivery-and-runtime.md`](30-delivery-and-runtime.md) (release, delivery, gerbang runtime),
[`40-invariants.md`](40-invariants.md).

## Apa yang tinggal di core, dan kenapa cuma itu

`app/Licensing/` memegang **gerbangnya**, bukan seluruh mesin lisensi.
`ctx.license` menggerbangi *semua* paket, termasuk aktivasi DLabsOS core sendiri
(produk `dlabsos-core`) — kalau gerbang itu hidup di dalam folder paket, DLabsOS
**tidak bisa** aktivasi saat paket itu hilang/corrupt (ADR-326).

Yang **tidak** ikut: apa yang dijual (`Catalog/`), byte rilisnya (`Package/`), dan
seluruh penerbitan. Node yang tak pernah berbelanja tetap bisa memverifikasi
lisensinya tanpa satu pun di antaranya.

Arah dependensi yang berlaku — satu arah, dijaga uji
(`tests/Unit/Licensing/LicenseLifecycleTest.php` menolak `App\Plugins\*` di
`app/Licensing/`, bahkan di komentar):

```
paket (DMarket, DMarketIssuance, DMarketOps, …)  ──uses──▶  app/Licensing (core)
app/Licensing                                     ──NEVER──▶  App\Plugins\*
```

Saat core perlu memberi tahu paket bahwa sesuatu terjadi, ia **memancarkan
event**, bukan memanggil: `CertRevoked` (cert dicabut ⇒ artefak katalog/paket
ikut lenyap) dan `AuthorityEventStored` (cert tiba ⇒ artefak yang menunggunya
keluar dari quarantine). Keduanya ditangani listener di paket `DMarket`
(ADR-364). Pola yang sama dipakai `PinnedBlobRegistry` untuk blob yang wajib
dipin.

Rust (`daemons/p2p/`) **tidak disentuh sama sekali** oleh licensing — kernel P2P
100% kernel-owned, nol pekerjaan Rust untuk DMarket/DWallet (ADR-201 & ADR-202,
lihat [`../../ADR.md`](../../ADR.md)).

## Tiga lapis: verifikasi, perdagangan, penerbitan

| Lapis | Lokasi | Isi | Terkirim ke siapa |
|---|---|---|---|
| **Verifikasi** | `app/Licensing/` (core) | canonical, cert, governance, fold, verifier, store, runtime gate | **setiap** node |
| **Kustodi kunci** | `app/KeyVault/` (core) | `HotKeyVault`, `KeyEnvelope`, `MachineId`, `UnlocksRoleKey`/`UnlocksKey` | **setiap** node — pembeli menandatangani order sendiri (ADR-365) |
| **Perdagangan** | paket `DMarket` (protected) | `Catalog/`, `Package/`, alur order pembeli, `VaultPayloads`, UI | setiap node — ia jalur pemulihan lisensi |
| **Penerbitan** | paket `DMarketIssuance` (headless) | `Issuance/`, ceremony root, publikasi katalog & rilis, CLI | **hanya mesin penerbit** |
| **Wajah operasional** | `DMarketGovernance`, `DMarketCatalog`, `DMarketOrderApproval`, `DMarketResellerAdmin`, `DMarketReleasePublishing`, `DMarketOps`, `DMarketReseller` | UI, routes, controller | hanya mesin kantor/mitra |

Paket penerbitan **headless** (ADR-017): punya provider & command ceremony, tanpa
window, dan tak muncul di dock. Perilaku command-nya identik siapa pun
penjalannya; yang membedakan admin dari reseller hanyalah cert & key yang
di-unlock. Preseden yang sama diikuti `DWalletIssuance`.

Sisi pembeli dan sisi penerbit **dipisah kelas**, bukan cuma dipisah folder:
`LicenseOrderInbox` (menerima lisensi) versus `LicenseOrderApproval`
(menerbitkannya). Menerima lisensi tak butuh kunci, cert, atau ceremony apa pun —
selama keduanya satu kelas, App Store yang dikirim ke pembeli menuntut kelas
penerbitan yang tak pernah terpasang di mesinnya (ADR-363).

Payload privat lisensi disimpan **pembeli**, jadi `VaultPayloads` + tabel
`license_bundle_vault` milik paket `DMarket`. Core cuma punya kontraknya
(`PayloadVault`) dengan binding bawaan `NoPayloadVault` — vault kosong menggeser
entitlement ke arah aman: tanpa payload privat, renew/migrate tak terbaca
(ADR-362), jadi lisensi tampak habis lebih awal, bukan tampak hidup lebih lama.

## Peta modul `app/Licensing/`

- **Fondasi (PHP murni, tanpa Eloquent):** `Canonical` (canonical encoding
  deterministik + sha256 + sign/verify ed25519 lewat `ext-sodium`, seed 32-byte
  kompatibel `iroh::SecretKey`), `DomainSeparation` (tag domain
  `DLABSOS-DMARKET-V1\0`, `network_id`, daftar `object_type` kanonik termasuk 4
  objek order — mencegah replay lintas network/object type), `SignedStruct`,
  `Capability` (enum tertutup kosakata capability, `license.issue`, …).
- **`Cert/` — identitas penandatangan:** `RootPolicy` (M-of-N; menolak `threshold < 1`, dedup **per pubkey** bukan per
  `key_id`), `RootRotation` (dual-threshold), `OperationalSignerCert`,
  `ResellerCert`, `ReleaseSignerCert`, `ProductScope`, `SignerEndpointBinding`
  (cukup 1 signature signer-key; `signature_by_endpoint_key` opsional — ADR-304).
- **`Governance/` — forest per-authority:** `AuthorityEvent` (termasuk `cert-issue`/`cert-revoke`), `QuotaTopup`,
  `CascadeRevoke`.
- **`License/` — forest per-issuer:** `LicensePayload` (privat, tak pernah lewat
  feed publik), `IssuerEvent` (publik, signed), `LicenseBundle` (paket offline),
  `LicenseFold`, `Entitlement`/`EntitlementState`
  (`active`/`expired`/`revoked`/`quarantined`/`absent`), `PayloadVault` (kontrak
  baca payload privat; implementasinya milik `dmarket-licensing-kit`).
  `LicenseFold` menerima entri **tanpa** payload — event publik yang payload
  privatnya tak dimiliki node ini — dan dari entri seperti itu hanya
  **pencabutan** yang boleh dibaca (ADR-361/ADR-362).
- **`Verifier/`:** `ChainVerifier` (reverse-chain: signature → cert → root threshold →
  capability/scope → chain continuity → cascade authorization), `ForkDetector`
  (deteksi equivocation murni — **tidak** memilih cabang canonical, sama seperti
  kontrak kernel `feed()`, lihat [`../50-workspace/70-p2p/50-feed.md`](../50-workspace/70-p2p/50-feed.md)),
  `QuotaVerifier` (kuota efektif + kontinuitas `issue_counter`).
- **`Store/` — persistence + jaringan:** content-addressed (`event_hash` = PK), append-only, status `valid`/`quarantined`.
  `LicenseTopic` (feed_id well-known `sha256("dlabsos-license-forest-v1:"||network_id)`),
  `LicenseIngestPipeline`/`AuthorityIngestPipeline` (verify+persist 8 langkah, reuse
  penuh `Verifier\*`), `CertResolver` (+ `isRevoked()`/`revokedCertIds()` sebagai
  sumber tunggal), `RootPolicyStore`/`RootPolicyResolver`/`StaticRootPolicyResolver`,
  `EntitlementRefresher` (menghitung ulang cache entitlement tiap event jadi
  `valid` di feed — dipanggil `LicenseFeedIngestListener` dan `license:catch-up`,
  supaya pencabutan tak lagi menunggu penjual mengirim ulang bundle),
  `LicenseStore` (facade query: `tipFor()`, `entitlementFor()`, `forkedIssuers()`,
  `reprocessQuarantine()`, `statusSummary()`), `EntitlementCacheUpdater`,
  `CheckpointBuilder` (+ `RollbackDetectedException`), `WireCodec`.
- **`Runtime/` — gerbang:** `LicenseService`, `LicenseDecision`,
  `LicenseFreshness`, `GateReadiness`/`GateSnapshot`, `Trial/*`.

Dua modul berikut **bukan** bagian core — keduanya milik paket `DMarket`
(`App\Plugins\DMarket\*`), didokumentasikan di sini karena verifikasinya
memakai `Cert/` + `Verifier/` di atas:

- **`Catalog/` — apa yang dijual:** `ProductDefinition`, `VendorOffer`, `CatalogVerifier` (cert → revocation → root
  threshold → validity → product scope → signature), `CatalogIngestPipeline`
  (quarantine untuk rujukan yang belum tiba, tolak permanen untuk yang tak akan
  sembuh), `MarketStore` (`verified*()`), `CatalogTopic`, `CatalogWireCodec`.
- **`Package/` — byte-nya:** `PackageRelease` (`artifact_format`, `platform`, `compatibility`, `manifest_hash`,
  `source_protection`), `PackageWithdrawal`, `PackageVerifier`,
  `PackageIngestPipeline`, `PackageStore` (`installableReleases()` menyaring yang
  ditarik + platform tak cocok), `ArtifactFetcher`/`ArtifactVerifier`/
  `ArtifactInspector`, `MirrorDirectory`, `PackageDeliveryService`,
  `PackageInstaller`.

Tabel core (`database/migrations/`):
`license_{issuer_events,authority_events,checkpoints,entitlement_cache,trials,gate_snapshots}`
dan `dmarket_orders` (milik `App\Commerce`, dipakai kedua vertikal).
Milik paket `DMarket`: `dmarket_catalog_{products,offers}`,
`dmarket_package_{releases,withdrawals}`, `license_bundle_vault`.
Milik paket `DMarketIssuance`: `license_approval_journal`.

## Kontrak yang dipakai dari luar

### `LicenseService` (PHP)

```php
$license->status($productId);                          // membaca saja
$license->require($productId, ['allow_trial' => true]); // boleh MEMULAI trial
```

Keduanya mengembalikan `LicenseDecision` (`productId`, `status`, `allowed`,
`licenseId`, `effectiveExpiry`, `reasonCode`, `trial`). `allowed` hanya `true`
kalau entitlement `active` **atau** masa coba hidup dan pemanggil mengizinkannya.

**Yang dijamin:** derivasi murni dari `EntitlementCacheRecord` lokal + baris trial
lokal. **Yang tidak dijamin:** kesegaran — keputusan dibuat dari apa yang sudah
tiba di store node ini; kesegaran dilaporkan terpisah (`LicenseFreshness`:
`stale` setelah 86400 detik tanpa sinkron, `forked`), dan di sisi buyer itu
**indikator, bukan gerbang**. Aturan yang mengikat: **adanya entitlement —
keadaan apa pun — menutup jalur trial**, kalau tidak lisensi yang baru dicabut
justru menghadiahkan masa coba baru.

### Middleware `RequireLicense`

Alias `'license'` di `bootstrap/app.php`, dipakai
`->middleware('license:{product_id}')` di route file plugin. Fail-closed: apa pun
selain `allowed` ditolak 403 JSON `{error: 'license_required', ...decision}`.
**Belum dipasang di route produksi mana pun** — dikunci test lewat route
khusus-test.

### `ctx.license` (frontend)

`resources/js/kernel/license/client.js` — cache module-level, fetch-on-demand
(bukan Svelte store):

- `status(productId)` → `GET /api/licenses/decision/{product_id}` (membaca);
  `require(productId)` → `POST …/require` (boleh memulai trial — POST justru
  karena ia mengubah keadaan).
- `refresh(productId)` — invalidasi cache + notify listener.
- `onChange(productId, cb)` — push sungguhan: server memancarkan
  `EntitlementChanged` (ShouldBroadcastNow, channel publik `licenses`) tiap kali
  keadaan benar-benar bergerak. Tanpa Echo (`npm run dev` tanpa `reverb:start`)
  jalur ini diam, refresh manual tetap bekerja. Payload broadcast hanya
  pemberitahuan "ada yang berubah" — keputusannya tetap milik server lewat
  endpoint decision.

### Endpoint

| Route | Sifat |
|---|---|
| `GET /api/licenses/status` | ringkasan forest + `core_gate` + `recovery_surfaces` + `freshness`. **Ikut menulis**: satu baris pengamatan per hari (`GateReadiness::snapshotToday()`). |
| `GET /api/licenses/entitlements/{product_id}` | row mentah `EntitlementCacheRecord`, murni debug. |
| `GET /api/licenses/decision/{product_id}` | `LicenseDecision`. Memajukan high-water mark jam trial (efek jinak), tak pernah memulai trial. |
| `POST /api/licenses/decision/{product_id}/require` | gerbang; boleh memulai trial. Menuntut `Sec-Fetch-Site: same-origin`. |
| `GET /api/licenses/events` | introspeksi event tersimpan. |

Tak satu pun endpoint di `/api/licenses/*` benar-benar side-effect-free — jangan
perlakukan yang GET sebagai murni baca.

### Loader gating

Tiga titik mount memeriksa manifest sebelum memuat bundle: `Window.svelte`
(plugin & widget surface `window`) dan `WidgetHost.svelte::surface()` (surface
`rail`/`overlay`). Manifest boleh punya field opsional:

```json
"license": { "product_id": "dlabsos-dkit", "required": true, "trial": { "days": 30 } }
```

**Fail-open**: manifest tanpa `license` atau tanpa `required: true` tidak pernah
digerbang. `widgetLoader.js::listWidgetSurfaces()` meneruskan field ini apa adanya
(`null` kalau tak ada); `pluginRegistry.js` melakukan hal yang sama untuk plugin.
Saat gerbang menutup, `LicenseGate.svelte` di-mount imperatif ke body
window/surface **menggantikan** plugin/widget-nya (layar pengganti, bukan modal)
— bundle premiumnya tak ikut ter-lazy-load.

`trial.days` di manifest **tidak menentukan apa pun**. Lama masa coba tinggal di
`config/licensing.php → trial_days`, karena manifest ikut di dalam paket yang
dipasang user: kalau ia boleh menyebut lama trialnya sendiri, paket mana pun bisa
memberi dirinya trial abadi. `default` 0 = produk yang tak disebut tidak
menawarkan trial (fail-closed); batas atas 30 hari ditegakkan `TrialService`.

## Alur end-to-end

```
root ceremony ─▶ OperationalSignerCert / ResellerCert / ReleaseSignerCert
      └─▶ ProductDefinition + VendorOffer + PackageRelease ─(CatalogTopic feed)─▶ buyer
buyer: OrderRequest ─▶ OrderAccepted ─▶ PaymentReported ─▶ OrderApproved
       (mailbox app=dmarket-order, ECDH X25519 + ed25519)
seller: approve() ─▶ LicenseIssuanceService::issue()
        ─▶ LicenseBundle ─(mailbox app=dmarket-license)─▶ LicenseBundleImporter
buyer: EntitlementCacheRecord(state=active) ─▶ ctx.license / RequireLicense
       FetchPurchasedArtifactJob ─▶ byte artifact
```

- **Katalog.** Produk & offer diterbitkan `CatalogPublishService` (kit) atau UI
  `DMarketCatalog`/`DMarketReseller`, disebar lewat `CatalogTopic`. Release memakai
  **topic yang sama** dengan kind berbeda (`PackageWireCodec`) — peer yang sudah
  subscribe katalog otomatis menerima release tanpa subscription kedua.
  `CatalogFeedIngestListener` menangani keduanya.
- **Order.** Protokol bersama tinggal di `App\Commerce\Order\*` (core): 4 wire
  object + `OrderStatus`/`OrderStateMachine`/`OrderTopic`/`OrderRecord`/
  `OrderService` + `OrderMessenger` (gerbang "kontak dikenal", satu tempat) dan
  `OrderRecords`. Yang hanya bermakna untuk lisensi tinggal di kit: `OrderApproved`
  + `LicenseOrderService`. `OrderStateMachine` dipilih per
  `dmarket_orders.vertical` (`license` default; `marketplace` tak punya transisi ke
  `approved`); kunci penandatangan diabstraksi `App\Commerce\SigningKey` supaya
  core tak bergantung pada kit. `dmarket_orders` **local-only per-pihak**, PK
  komposit `(order_id, role)`. Buyer menandatangani `OrderRequest` dengan role
  KeyVault `buyer` — private key node P2P hidup di proses daemon Rust dan tak punya
  arbitrary-sign API.
- **Penerbitan.** `approve()` memanggil `LicenseIssuanceService::issue()`
  (`orderRefHash` = `order_id`). Idempoten dua lapis: guard di `OrderService`
  (order sudah `approved`/`delivered` → return existing) + journal
  `license_approval_journal` (write-ahead: payload lengkap **sebelum** sign, jadi
  retry pasca-crash me-replay payload identik → `event_hash` identik → ingest kedua
  `Duplicate`). Penerbit mem-persist payload miliknya sendiri ke
  `license_bundle_vault` tiap event lolos ingest — tanpa itu `renew()`/`revoke()`/
  `migrate()` mustahil dijalankan dan `migrate()` selalu gagal "chain putus".
- **Pengiriman bundle.** `LicenseBundleAssembler` → `LicenseBundleMailboxSender`
  (app `dmarket-license`). `id` mailbox = `event_hash` IssuerEvent utama, **bukan**
  `license_id`: tiap issue/renew/revoke/migrate = event baru = id baru
  ([`../50-workspace/70-p2p/40-mailbox.md`](../50-workspace/70-p2p/40-mailbox.md)).
  Prasyarat: recipient wajib sudah jadi kontak CRDT (`enc_pubkey` terisi), dicek
  eksplisit, tak auto-add. `LicenseBundleImporter` **100% offline** — tak pernah
  menyentuh `P2pService`, reuse pipeline ingest core. Auto-kirim setelah
  `license:issue` tidak ada: `license:bundle:send` operator-triggered.
- **Masuknya event.** Dua jalur ke pipeline yang sama (dedupe by-hash, aman
  dipanggil berulang): listener SSE lewat `php artisan p2p:listen`
  (`LicenseFeedIngestListener`, `CatalogFeedIngestListener`,
  `LicenseBundleMailboxListener`, `DMarketOrderMailboxListener`) dan
  `license:catch-up`/`catalog:catch-up`. Frame invalid di-log dan dilewati, tak
  pernah dilempar keluar — satu frame rusak tak boleh menjatuhkan koneksi SSE.
- **Byte artifact.** Buyer **menarik**, penjual tidak mendorong:
  `DMarketOrderMailboxListener` mengantrekan `FetchPurchasedArtifactJob` sesudah
  `order-approved` — job, bukan inline, karena listener hidup di dalam koneksi SSE
  yang tak boleh ditahan puluhan detik. `PackageDeliveryService` mencatat ke
  `dmarket_orders.fulfillment_json` (kunci `package`) **tanpa status order baru**:
  order selesai begitu lisensinya sampai; byte adalah keadaan terpisah yang boleh
  tertinggal. Artifact disimpan content-addressed di
  `storage/app/dmarket/artifacts/{sha256}.zip` — nama file SELALU hash bytes-nya
  sendiri; sha256/size/manifest_hash dihitung **server** dari bytes yang diterima,
  bukan klaim client.

## Root ceremony orchestration

Root private key **tak pernah** masuk browser atau proses server.
`DMarketGovernance/Http/Controllers/RootCeremonyController.php` hanyalah wrapper
HTTP di atas service kit yang sama dipakai CLI: `governance:root:draft` (susun
struct) → `governance:root:sign-share {request-id} {holder}` **di terminal**, tiap
pemegang share, menghasilkan JSON `{key_id, signature}` → diimpor lewat endpoint
`storeSignature` atau `governance:root:aggregate-publish`.

`RootShareEnvelope` memakai `recovery_secret`, **bukan** machine-id, supaya share
portable ke penyimpanan fisik tersegel. `RootCeremonyAggregator` hanya
menggabungkan `{key_id, signature}` independen jadi `root_signatures` siap pakai
`RootPolicy::verifyThresholdSignatures()` — tak pernah menyentuh private key
siapa pun.

Cert operasional diterbitkan lewat antrean `DMarketOps` dua fase: **"Ajukan"**
(siapkan key pemohon + simpan row `dmarket_ops_signing_requests`, tanpa menyentuh
root) dan **"Antrean"** (tinjau + terbitkan, Root Council menandatangani).
Pengajuan datang dari form plugin itu (mode `passphrase`) atau dari plugin pemilik
key lewat interface `SigningRequestQueue` (mode `holder_pubkey`) — **bukan** HTTP
internal antar plugin. Ceremony 9-langkah di `CertIssuanceCeremony::issue()`,
validasi field per cert type di `Issuance\CertFieldSpec`, tipe→vault di
`KeyVault\Support\CertVaultRole`.

## KeyVault (core, dipakai siapa pun yang menandatangani)

`app/KeyVault/` — `ext-sodium` (Argon2id via
`sodium_crypto_pwhash`, AEAD `xchacha20poly1305_ietf`), tanpa dependency Composer
baru. `HotKeyVault` mengurus generate/unlock/rewrap + idle-lock (default 15
menit) + backoff 5 gagal beruntun; private key **hanya** di memory proses
(`UnlockedKey`), tak pernah ditulis balik plaintext. Envelope disimpan di
`storage/licensing/` (gitignored, per-mesin).

**Key nyata hidup per-cert**, mis.
`storage/licensing/keys/operational-signer/{cert_id}.envelope.json` — lokasinya
diturunkan `CertVaultRole::path()`/`envelopeRole()` dari `--cert-id`. Sepuluh
command penandatanganan (`license:issue/renew/revoke/migrate`,
`order:accept/approve`, `catalog:publish-product/offer`,
`reseller:topup/cascade-revoke`) memakai `UnlocksKey::unlockSigningKey()`:
`--role` yang diisi operator tetap dihormati sebagai escape hatch, kalau kosong
lokasinya diturunkan dari cert. Jalur role **datar** yang memang benar tidak
disentuh: `buyer`/`merchant` (`order:submit`, `order:report-payment`, `market:*`,
`listing:*`).

`MachineId/` menyediakan adapter macOS (`ioreg`, satu-satunya yang diverifikasi
nyata), Windows (`reg query`), Linux (`/etc/machine-id`). Bukan secret, tak
pernah masuk ledger/cert.

## Gerbang core (`core_gate`)

`config/licensing.core_gate` bernilai **`false`, dan itu keputusan sadar**, bukan
kelalaian — lihat ADR-904 di [`../../ADR.md`](../../ADR.md). Mengarmirnya memulai jam
trial 30 hari yang sungguhan di instalasi yang belum punya entitlement, dan ini
satu-satunya saklar di repo yang bisa mengunci pemilik dari desktopnya sendiri.
Mekanismenya sendiri lengkap dan diuji:

- `dlabsos-core` punya jatah trial **30 hari** di `config/licensing.trial_days`.
  Tanpa baris itu, `default` 0 berarti gerbang menutup di request pertama tanpa
  bantalan sehari pun. Dijaga
  `tests/Feature/Licensing/Runtime/CoreTrialConfigTest.php`, sengaja terhadap
  config NYATA — `TrialServiceTest` meng-override config sehingga buta terhadap
  kekosongan ini.
- Jam 30 hari itu mulai berjalan **pada hari gerbangnya diarmir**:
  `Window.svelte`/`WidgetHost.svelte` hanya memanggil `license.require(CORE)`
  sesudah `isCoreGateArmed()` (server) menjawab `true`.
- `recovery_surfaces` (`config/licensing.php`, dikirim lewat
  `/api/licenses/status`) = permukaan yang tetap terbuka saat core tak
  berlisensi. Ini **bukan** daftar "yang gratis" — ini daftar "yang dibutuhkan
  untuk keluar dari keadaan ini": membeli/mengaktifkan lisensi (`dmarket*`),
  mendiagnosa (`dsystem`), sinkronisasi mesh (`dchat`), dan `metrics`
  (satu-satunya widget — "mesinnya sehat atau tidak" harus tetap terjawab).
  Daftarnya di server, bukan di `restrictedShell.js`, supaya `GateReadiness`
  menghitung dampak dari daftar yang sama persis.
- `core_gate: true` **tanpa** daftar pemulihan diperlakukan sebagai "jangan
  menggerbang" — gerbang tanpa jalan keluar lebih buruk daripada tidak
  menggerbang sama sekali. Dijaga `restricted-shell.test.js`.
- Surface rail/overlay yang tergerbang **disembunyikan**
  (`surfacesBlockedByCoreGate()`), sementara WINDOW tetap menampilkan
  `LicenseGate` — di sana user membukanya sendiri, jadi penjelasan "kenapa tak
  bisa dibuka" memang yang dicari. Fail-open: server bisu ⇒ desktop tampil utuh.
- `GateReadiness::simulate()` menghitung permukaan yang AKAN tertutup (dipisah
  plugin/widget — window bisa dibuka lagi nanti, rail yang mati menatap balik
  sepanjang waktu); `snapshotToday()` menulis satu baris per hari ke
  `license_gate_snapshots` (`observed_on` unique) dari
  `LicensingController::status()` — tanpa scheduler, repo ini sengaja tak punya.
  Observasi memakai `status()` yang tak pernah memulai trial, jadi mengamati
  tidak membakar masa coba yang diamati. "Hari" mengikuti `app.timezone` (UTC),
  jadi di mesin WIB pergantiannya pukul 07:00. Daftar paket terpasang diambil
  lewat kontrak `App\Contracts\InstalledSurfaces` +
  `App\Support\ManifestInstalledSurfaces`, karena `app/Licensing` wajib
  0-dependency ke `App\Plugins\*`.

Gerbang yang benar-benar menyala hari ini: **DKit** (`dlabsos-dkit`, trial 30
hari) — galeri komponen, bukan alat kerja, jadi kalau gerbangnya keliru yang
tertutup satu window.

## Batas & jebakan yang berlaku

- **Masa coba di-MAC dengan machine-id, bukan tanda tangan key panas** — trial
  harus bisa dievaluasi di request mana pun tanpa seorang pun mengetik
  passphrase. MAC mengikat seluruh field penentu termasuk high-water mark jam:
  baris yang disalin dari mesin lain jadi `trial-tampered`, jam mundur melewati
  toleransi 5 menit jadi `clock-suspicious` — yang terakhir **indikator, bukan
  vonis**, statusnya tetap `trial`. Tak ada `monotonic_elapsed_checkpoint`:
  monotonic clock PHP hidup sepanjang satu request saja.
- **`LicensePayload` privat tak pernah lewat feed publik.**
  `EntitlementCacheUpdater` menerima `$payloadsByCommitment` eksplisit dari
  pemanggil, bukan otomatis dari ingest publik. Yang TIDAK butuh payload:
  pencabutan — event publiknya membawa `replaces_commitment` yang menunjuk
  payload yang dipegang node ini, dan `commitment_salt` acak membuat tautan itu
  hanya terbaca oleh pemegangnya (ADR-361).
- **Jalur release terpisah dari jalur lisensi/katalog.** `CertResolver::resolve()`
  **tidak pernah** mengembalikan `ReleaseSignerCert` (fail-closed); konsumen
  release memakai `resolveReleaseSigner()` yang eksplisit. Cert release tak bisa
  menerbitkan lisensi/offer/produk dan sebaliknya. Dikunci
  `ReleaseSignerSeparationTest`.
- **Revocation berlaku dua lapis.** Sapu saat revoke tersimpan
  (`AuthorityIngestPipeline` memancarkan `CertRevoked` →
  `PurgeRevokedCertArtifacts` menghapus produk/offer/release milik cert itu —
  dihapus, bukan ditandai, supaya state akhirnya identik dengan kalau revoke
  datang lebih dulu) DAN gerbang saat baca
  (`MarketStore::verified*()`/`PackageStore::verified*()` menyaring
  `revokedCertIds()`, sengaja tanpa cache). Event dipancarkan dari pipeline,
  bukan listener feed — itu satu-satunya titik yang dilewati SEMUA jalur masuk
  revoke.
- **`PackageWithdrawal` sengaja tidak ikut disapu.** `verifyWithdrawal()` tidak
  mengharuskan penarikan ditandatangani cert yang sama dengan release-nya, jadi
  menghapus withdrawal milik cert yang dicabut bisa **menghidupkan kembali**
  release yang sudah ditarik — fail-open, kebalikan dari tujuan.
- **Cakupan `isRevoked()` adalah `cert-revoke` per-`cert_id`.** `cascade-revoke`
  di luarnya, konsisten dengan `RootCeremonyController::activeCerts()`.
- **Tidak ada auto-expire order.** Tak ada cron/scheduler/expire-saat-baca: di
  desktop single-user, order akan mati saat mesinnya kebetulan menyala dan tak
  mati saat kebetulan tidur. Yang berwenang menghanguskan adalah penjual
  (`OrderService::expire()`, notice `order-status`), dan **sebelum
  `payment_deadline` ditolak** — tenggat itu janji penjual sendiri; boleh
  dibatalkan kapan saja berarti angkanya tak bermakna.
- **`config/licensing.root_policy.root_keys` kosong secara default** = tak ada
  root terkonfigurasi ⇒ ingest event root-authored fail-closed. Root policy nyata
  DB-backed (`Setting licensing_root_policy` via `RootPolicyStore`); blok config
  hanya fallback sampai row-nya ada. Isinya boleh datang dari env
  `LICENSING_ROOT_KEYS` (JSON array `{key_id,pubkey}`), dan parsing di config
  sengaja **lenient** — JSON rusak jadi `[]`, yaitu arah fail-closed. Yang memeriksa
  dengan keras adalah `license:root-policy:seed`.
- **`allow_insecure_ui_bootstrap` default `false` dan harus tetap begitu di
  `.env`.** Endpoint `POST /root/bootstrap` menggenerate root private key lewat
  proses server — prototipe alur UX, bukan pola aman produksi.
- **Batas kernel blob: `MAX_BLOB` 64 MB, tanpa resume.** Karena itu tombol
  Jeda/Batal dan progress persen di tab "Paket" sengaja tidak dibuat — `POST
  /blobs/pull` satu panggilan blocking, jadi tombol jeda di sana akan bohong.
- **Buyer node baru butuh RootPolicy genesis ter-bake** untuk bisa memverifikasi
  cert apa pun, dan jalur resminya `php artisan license:root-policy:seed`
  (`--file=` berkas JSON, atau env `LICENSING_ROOT_KEYS`; `--force`, `--dry-run`).
  Yang ditanam hanya **public key + threshold** — private key root tak pernah
  menyentuh jalur ini. Sifatnya: idempoten, **menolak menimpa** policy yang sudah
  tersimpan tanpa `--force` (kalau tidak, sebuah instalasi bisa dialihkan ke root
  lain hanya dengan boot ulang), memeriksa pubkey 64-hex + threshold dalam rentang +
  pubkey unik, dan **exit 0 saat tak ada genesis** karena `entrypoint.sh`
  memanggilnya tiap boot di bawah `set -e`.

## Yang belum ada

- **Menyalakan gerbang core** (`core_gate`) + memasang `RequireLicense` di route
  produksi. Mekanismenya ada dan diuji; uji restricted shell di browser belum
  dijalankan karena menyalakannya di mesin ini memulai jam 30 hari sungguhan dan
  mengubah desktop yang sedang dipakai. Itu keputusan pemilik, bukan efek samping
  sebuah uji (ADR-904).
- **Protokol permintaan top-up reseller→admin** — tak ada mailbox app untuk itu;
  tombol "Minta Top-up" dihapus alih-alih dipalsukan. Sama untuk "Rotasi
  Endpoint" (binding menempel pada offer, tak punya forest sendiri) dan "Tandai
  Masalah Bayar" (tak ada transisi seller-triggered di `OrderStateMachine`).
- **Mesh gossip lintas 2+ mesin LAN** belum diuji; uji lintas-host yang sudah
  berhasil memakai 2 peer container di VPS + relay iroh.
- **Upgrade path macOS Keychain/Secure Enclave/TPM/FIDO2** — pasca-v1, bukan
  blocker (lihat [`10-trust-chain.md`](10-trust-chain.md)).

## Uji

- `tests/Unit/Licensing/` — canonical & golden vectors
  (`tests/Fixtures/licensing/golden-vectors.json`), trust chain, fork, kuota &
  delegasi, lifecycle, runtime.
- `tests/Feature/Licensing/` — ingest pipeline, listener feed, catch-up,
  controller, katalog, package, KeyVault CLI, runtime/trial/gate.
- `plugins/DMarketIssuance/Tests/` — issuance, journal idempotency, migration
  guard, bundle round-trip offline, root ceremony.
- `plugins/DMarketGoods/Tests/` — listing, pencarian, pemenuhan, reputasi.
- `resources/js/__tests__/restricted-shell.test.js` — fail-open gerbang core.
