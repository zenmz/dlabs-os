# DMarket Release Publishing

Panel Publikasi Release untuk **Release Signer** — publish/withdraw artifact
release produk (plugin/widget yang dijual di DMarket). Dipecah dari
`DMarketAdmin` (2026-07-29), **berhenti jadi prototipe mock 2026-08-06**:
sekarang menandatangani `PackageRelease` sungguhan dan menyebarkannya lewat
feed MarketStore.

## Boundary keamanan

Release Signer **berbeda cert dari Operational Signer** (license issuer) —
disengaja terpisah (release ≠ pengeluaran lisensi). Pemisahan ini ditegakkan
di kode, bukan sekadar konvensi: `CertResolver::resolve()` (jalur lisensi &
katalog) **tidak pernah** mengembalikan `ReleaseSignerCert`, dan verifier
release memakai `resolveReleaseSigner()` yang terpisah. Cert operational tak
bisa menandatangani release; cert release tak bisa menjual atau menerbitkan
lisensi. Dikunci `tests/Feature/Licensing/Package/ReleaseSignerSeparationTest.php`.

Key release disimpan sebagai envelope ber-passphrase per cert_id di vault
lokal (`release-signer/{cert_id}`, `KeyEnvelope::ROLE_RELEASE_SIGNER`) — pola
sama `DMarketOps` untuk operational signer.

## Alur pakai

1. **Buat key** (dialog unlock → "Buat Key"): membuat envelope ber-passphrase,
   menampilkan `holder_pubkey`.
2. **Daftarkan cert** lewat panel Pendaftaran Key: `cert_type=release-signer`
   dengan `holder_pubkey` dari langkah 1 (kalau pubkey tak dikirim, ceremony
   menggenerate seed baru yang tak punya vault — release tak akan bisa
   ditandatangani).
3. **Publish release**: pilih zip hasil `plugin:pack`/`widget:pack`, isi
   product_id (produknya harus sudah ada di katalog & terverifikasi), versi,
   platform, kompatibilitas kernel. sha256/ukuran/`manifest_hash` dihitung
   **server** dari bytes yang diterima, bukan klaim client.
4. **Withdraw** bila perlu: menerbitkan `PackageWithdrawal` — memblok install
   baru, TIDAK menghapus release lama maupun yang sudah terpasang.

## Struktur

```
plugins/DMarketReleasePublishing/
├── DMarketReleasePublishingServiceProvider.php
├── routes.php
├── Http/Controllers/DMarketReleasePublishingController.php
├── manifest.json
└── README.md

plugins/DMarketReleasePublishing/frontend/
├── main.js · context.js · App.svelte
├── store/release-publishing.svelte.js
└── components/
    ├── ReleasePublishing.svelte
    ├── ReleaseDetail.svelte
    ├── ReleaseForm.svelte
    └── UnlockReleaseSignerDialog.svelte
```

Domain & store-nya sendiri BUKAN milik plugin ini — ada di core
`app/Licensing/Package/*` (+ model di `app/Licensing/Store/Models/`) dan
`packages/dmarket-licensing-kit/src/Package/*`, konsisten dengan
`DMarketCatalog`. Plugin ini murni glue HTTP + UI.

Dialog unlock-nya LOKAL (bukan `kernel/components/dmarket/UnlockSignerDialog`)
karena cert_id release signer tak pernah prakonfigurasi — dialog harus
menanyakannya, sementara komponen kernel mengasumsikan certId sudah diketahui
host.

## Yang BELUM ada

Transfer **byte** artifact ke buyer (blob P2P), mirror/availability discovery,
dan verifikasi+install di sisi buyer. Yang selesai di sini adalah *metadata
release yang sah* — bukan pengirimannya. Artifact tersimpan lokal
content-addressed di `storage/app/dmarket/artifacts/{sha256}.zip` dan belum
punya endpoint unduh.
