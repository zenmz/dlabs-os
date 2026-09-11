# DMarket

Satu aplikasi, **dua vertikal**: aktivasi/lisensi DLabsOS dan jual-beli **barang
fisik** antar peer. Rencana arsitektur lengkap ada di
[`docs/10-planning/50-dmarket/`](../../docs/10-planning/50-dmarket/README.md).

> **Status: tersambung ke mesin sungguhan, bukan lagi mock.** Versi lama README ini
> menulis "prototipe UI dengan data mock, tanpa controller/route" — itu sudah tidak
> benar sejak jalur lisensi (slice 6A/6B) dan bagian Barang (M1–M4) mendarat.

## Dua vertikal, dan kenapa dipisah tegas

| | Lisensi DLabsOS | Barang (P2P) |
|---|---|---|
| Otoritas objek | Cert berantai ke root DLabs | **Self-signed** identitas penjual |
| Distribusi katalog | Satu feed global | Feed **per-penjual** + pencarian fan-out |
| Ujung transaksi | Entitlement (`ctx.license` terbuka) | Bukti serah-terima + reputasi |
| Peran kamu | pembeli | pembeli **dan** penjual |

Backend memisahkan keduanya sampai ke wire object dan state machine
([`35-order-protocol.md`](../../docs/10-planning/50-dmarket/35-order-protocol.md)).
UI ikut memisahkan **secara visual & bahasa**: sidebar punya dua bagian, dan barang
P2P DILARANG diberi penanda yang bisa dikira badge terverifikasi — jaminannya memang
tidak sama, dan menyamarkan itu adalah kegagalan produk, bukan detail estetika.

## Isi paket

```
plugins/DMarket/
├── manifest.json
├── routes.php                       # api/plugins/dmarket/* (+ /goods/*)
└── Http/Controllers/
    ├── DMarketBuyerController.php   # lisensi: katalog, order, entitlement
    ├── GoodsCatalogController.php   # barang: listing, lapak, follow, pencarian
    ├── GoodsOrderController.php     # barang: pemenuhan pesanan + PII
    ├── GoodsReputationController.php# barang: kesaksian & skor
    └── Concerns/UnlocksRoleKey.php  # gerbang passphrase (buyer & merchant)

plugins/DMarket/frontend/
├── main.js · App.svelte · context.js
├── store/market.svelte.js           # domain lisensi
├── store/goods.svelte.js            # domain barang (terpisah, sengaja)
├── components/storefront/           # lisensi
└── components/goods/                # barang: cari, lapak, pesanan, reputasi
```

Semua controller di sini **cuma glue HTTP** — logic domainnya hidup di core
(`App\Licensing\*`, `App\Commerce\*`, `App\Marketplace\*`), supaya aktivasi DLabsOS
tak pernah bergantung pada plugin storefront mana pun.

## Aturan tampilan yang mengikat (bukan preferensi)

Diturunkan dari dokumen desain; kalau salah satunya hilang saat UI ditulis ulang, itu
regresi:

- **Hasil pencarian tak pernah lengkap**, dan kata kuncinya terbaca peer yang
  dilewatinya. Server mengirim kalimatnya (`notice`) supaya tak bergantung ingatan.
- **Pihak yang membayar lebih dulu menanggung risiko penuh** — tampil sebelum
  transaksi, bukan setelah bermasalah.
- **Sengketa dicatat, bukan diputus**: tak ada penahanan dana, pembatalan, atau
  pemenang.
- **Alamat tak pernah ikut daftar**; hanya komitmen hash-nya, dan isinya cuma keluar
  lewat permintaan eksplisit (`reveal_contact`).
- **Reputasi "menurut jaringanmu"**, bukan fakta — dan **ketiadaan skor bukan tanda
  buruk**.

## Peran operasional ada di plugin lain

Paket ini untuk pemakai biasa (membeli lisensi, berjualan & berbelanja barang).
Fungsi operator/penerbit dipecah per fungsi: `DMarketGovernance`,
`DMarketCatalog`, `DMarketOrderApproval`, `DMarketResellerAdmin`,
`DMarketReleasePublishing`, `DMarketOps` — lihat baris
ADR-337 di [`docs/ADR.md`](../../docs/ADR.md).

## Field manifest `protected`

`manifest.json` menandai `"protected": true` — DMarket adalah **plugin bawaan**
(system plugin) dan **tak bisa dicopot**: `plugin:uninstall` berhenti sebelum
menyentuh migrasi atau file, dan `--force` tidak membukanya. Aturannya tinggal di
`App\Support\ProtectedPackage` dan dipakai bersama `widget:uninstall` +
`DSystemInventory` (yang menggerbangi DSystem UI & MCP `UninstallTool`).

Alasannya bukan kerapian: storefront ini adalah tempat lisensi dibeli dan
dipulihkan. Kalau ia bisa hilang, tak ada jalan menyembuhkan sistem dari dalam.
