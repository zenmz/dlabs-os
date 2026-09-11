# DMarket Order Approval

Kotak order sisi penjual untuk Operational Admin Signer: lihat order masuk,
terima/tolak, lalu Approve → menerbitkan lisensi. Dipecah dari plugin admin
monolitik lama — alasan pemecahan jadi plugin granular per fungsi ada di
ADR-337 ([`docs/ADR.md`](../../docs/ADR.md)).

## Status: backend nyata

Sejak audit 2026-07-30 plugin ini **tidak lagi mock**. Controller memanggil
`App\Commerce\Order\OrderService` (accept/reject) dan
`DLabs\DMarketLicensingKit\Order\LicenseOrderService::approve` (terbitkan
lisensi) — service yang PERSIS SAMA dipakai portal reseller. Tak ada aturan
bisnis kedua di sini; pembedanya hanya vault key yang dipakai menandatangani.

Fitur "tandai PaymentProblem" yang sempat ada di prototipe **dihapus, bukan
disembunyikan**: tak ada transisi seller-triggered untuk itu di
`OrderStateMachine`, jadi tombolnya hanya bisa jadi toast palsu.

Vault key: `operational-signer/{cert_id}` + `KeyEnvelope::ROLE_OPERATIONAL_ADMIN`.

## Inbox disaring per cert

`index()` hanya mengembalikan order lisensi untuk cert operational signer yang
**key-nya ada di mesin ini** (`LocalCertOwnership`), plus keranjang terpisah
`unknown_orders` untuk order yang offer-nya tak ada di katalog lokal.

Sebelum 2026-08-11 query-nya `where('role','seller')` polos — order milik
reseller ikut nongol di sini, dan order vertikal barang bocor ke inbox lisensi.
`LicenseOrderService::approve()` juga kini menolak (403) kalau cert penerbit
bukan pemilik offer yang dipesan, karena filter tampilan saja tak menutup
endpoint yang bisa ditembak langsung.

## Endpoint

```
GET  api/plugins/dmarket-order-approval/orders
POST api/plugins/dmarket-order-approval/orders/{orderId}/accept
POST api/plugins/dmarket-order-approval/orders/{orderId}/reject
POST api/plugins/dmarket-order-approval/orders/{orderId}/approve
```

## Struktur

```
plugins/DMarketOrderApproval/
├── manifest.json
├── README.md
├── routes.php
├── DMarketOrderApprovalServiceProvider.php
└── Http/Controllers/DMarketOrderApprovalController.php

plugins/DMarketOrderApproval/frontend/
├── main.js
├── context.js
├── App.svelte
├── lib/status.js
├── store/order-approval.svelte.js
└── components/{OrderApprovals,OrderDetail}.svelte
```

Dialog unlock signer memakai komponen kernel
`resources/js/kernel/components/dmarket/UnlockSignerDialog.svelte`.

Test: `tests/Feature/Http/DMarketOrderApprovalControllerTest.php`.
