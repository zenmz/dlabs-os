# DMarket — App Store DLabsOS

Tempat lisensi dibeli, diaktifkan, dan paketnya dipasang. Rencana arsitektur
lengkap ada di
[`docs/10-planning/50-dmarket/`](../../docs/10-planning/50-dmarket/README.md).

## Isi paket

```
plugins/DMarket/
├── manifest.json
├── routes.php                       # api/plugins/dmarket/*
├── Http/Controllers/
│   ├── DMarketBuyerController.php   # katalog, order, entitlement
│   └── DMarketPackageController.php # tarik & pasang byte rilis
├── Listeners/
│   └── LicenseOrderMailboxListener.php
└── frontend/
    ├── main.js · App.svelte · context.js
    ├── store/market.svelte.js
    └── components/storefront/ · components/packages/
```

Controller di sini **cuma glue HTTP** — logic domainnya hidup di core
(`App\Licensing\*`, `App\Commerce\*`), supaya aktivasi DLabsOS tak pernah
bergantung pada plugin storefront mana pun.

## Lisensi memberi hak pakai; paket memberi byte-nya

Dua hal yang sengaja punya rute dan layar terpisah: lisensi aktif sementara
byte-nya belum sampai adalah keadaan yang **normal**, bukan kesalahan. Menyatukan
keduanya membuat keadaan itu tampak seperti kerusakan.

## Barang fisik ada di paket lain

Vertikal jual-beli barang antar peer tinggal di paket `DMarketGoods` dengan window
sendiri. Jaminannya berbeda tajam — objeknya self-signed tanpa rantai cert,
ujungnya serah-terima, dan sengketa **dicatat bukan diputus**. Satu window untuk
dua-duanya membuat pemakai mengira jaminannya sama.

## Peran operasional ada di paket lain

Paket ini untuk pemakai biasa. Fungsi operator/penerbit dipecah per fungsi:
`DMarketGovernance`, `DMarketCatalog`, `DMarketOrderApproval`,
`DMarketResellerAdmin`, `DMarketReleasePublishing`, `DMarketOps` — lihat baris
ADR-337 di [`docs/ADR.md`](../../docs/ADR.md). Paket-paket itu **tidak** dikirim
bersama core.

## Field manifest `protected`

`manifest.json` menandai `"protected": true` — DMarket adalah **paket bawaan** dan
**tak bisa dicopot**: `plugin:uninstall` berhenti sebelum menyentuh migrasi atau
file, dan `--force` tidak membukanya. Aturannya tinggal di
`App\Support\ProtectedPackage` dan dipakai bersama `widget:uninstall` +
`DSystemInventory` (yang menggerbangi DSystem UI & MCP `UninstallTool`).

Alasannya bukan kerapian: di sinilah lisensi dibeli dan dipulihkan. Kalau ia bisa
hilang, tak ada jalan menyembuhkan sistem dari dalam.
