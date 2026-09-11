# DMarket Catalog

Panel Kelola Katalog untuk Operational Admin Signer: daftar `ProductDefinition`,
terbitkan produk, dan terbitkan `VendorOffer` beserta `SignerEndpointBinding`
ber-tanda tangan. Dipecah dari `DMarketAdmin` — alasannya ADR-337
([`docs/ADR.md`](../../docs/ADR.md)).

## Status: backend nyata

Sejak audit 2026-07-30 plugin ini **tidak lagi mock**. Controller memanggil
`DLabs\DMarketLicensingKit\Catalog\CatalogPublishService` + `MarketStore`
sungguhan; store Svelte mem-`fetch()` endpoint di bawah, bukan data lokal.

Penerbitan offer termasuk membangun & menandatangani `SignerEndpointBinding`
(endpoint_id & encryption_pubkey di-resolve dari `P2pService`) — tanpa binding
itu buyer tak punya alamat untuk mengirim order.

Vault key: `operational-signer/{cert_id}` + `KeyEnvelope::ROLE_OPERATIONAL_ADMIN`.
Envelope-nya dibuat lewat alur "Ajukan" di `DMarketOps`.

## Endpoint

```
GET  api/plugins/dmarket-catalog/status
GET  api/plugins/dmarket-catalog/products
POST api/plugins/dmarket-catalog/products   ProductDefinition, signed
POST api/plugins/dmarket-catalog/offers     VendorOffer + SignerEndpointBinding, signed
```

`publishProduct` adalah satu-satunya jalur UI untuk menerbitkan
`ProductDefinition`; alternatifnya hanya CLI `catalog:publish-product`.

## Struktur

```
plugins/DMarketCatalog/
├── manifest.json
├── README.md
├── routes.php
├── DMarketCatalogServiceProvider.php
└── Http/Controllers/DMarketCatalogController.php

plugins/DMarketCatalog/frontend/
├── main.js
├── context.js
├── App.svelte
├── lib/status.js
├── store/catalog.svelte.js
└── components/{CatalogManagement,ProductForm,OfferForm}.svelte
```

Dialog unlock signer memakai komponen kernel
`resources/js/kernel/components/dmarket/UnlockSignerDialog.svelte`.

Test: `tests/Feature/Http/DMarketCatalogControllerTest.php`.
