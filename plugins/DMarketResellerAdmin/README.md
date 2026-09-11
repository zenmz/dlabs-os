# DMarket Reseller Admin

Panel "Kelola Reseller" untuk Operational Admin Signer — melihat daftar
ResellerCert aktif, top-up kuota, dan revoke cert (dengan pilihan cascade).
Dipecah dari `DMarketAdmin` — alasannya ADR-337
([`docs/ADR.md`](../../docs/ADR.md)).

**Beda dengan `DMarketReseller`**: nama mirip tapi fungsi berbeda total.
`plugins/DMarketReseller/` adalah portal milik reseller sendiri (pemegang
ResellerCert, menjual lisensi ke buyer). Plugin ini (`DMarketResellerAdmin`)
adalah panel milik **admin** untuk mengelola reseller-reseller tersebut dari
sisi operator (topup/revoke). Dua plugin ini tidak saling bergantung.

## Status: nyata (2026-08-06)

CLI dan UI sama-sama memanggil `GovernanceIssuanceService` yang sama — UI bukan
jalur kedua dengan aturan sendiri. Controller: `Http/Controllers/
DMarketResellerAdminController.php` (`GET resellers`, `POST resellers/{certId}/
topup`, `POST resellers/{certId}/cascade-revoke`).

Daftar reseller + kuota efektif dibaca lewat
`DLabs\DMarketLicensingKit\Reseller\ResellerDirectory` (di kit, bukan di plugin
ini — `DMarketReseller` memakainya juga dari sisi berlawanan, dan plugin tak
boleh saling impor). Terpakai dibaca dari `issue_counter` tip IssuerEvent:
angka yang sama yang menolak penerbitan saat kuota habis.

`mode=all` pada cascade-revoke **dikirim ke server dan ditolak di sana** (409,
wajib root ceremony di `DMarketGovernance`) — UI tidak menebak aturan itu
sendiri. `ResellerForm` dihapus: penerbitan ResellerCert baru memang wewenang
Root Council, bukan panel operasional ini.

Dua command CLI, tersambung ke `GovernanceIssuanceService` (paket
`dmarket-licensing-kit`):

- `reseller:topup` — otorisasi top-up kuota reseller (AuthorityEvent
  `action=quota-topup`, jalur signer-authored key admin).
- `reseller:cascade-revoke` — cabut cert reseller + (opsional) descendants,
  mode `none`/`from_issue_counter` (mode `all` ditolak di jalur ini, wajib
  root ceremony `governance:root:*` di plugin `DMarketGovernance`).

Pengajuan ResellerCert **baru** (`reseller.issue`) bukan wewenang plugin ini —
itu keputusan Root Council, diajukan lewat plugin `DMarketGovernance` (Root
Operations → cert-issue). Kalau reseller sudah membuat key sendiri di
mesinnya, sertakan `holder_pubkey`-nya saat mendaftarkan cert supaya ceremony
tak menggenerate seed baru yang tak punya vault.

## Struktur

```
plugins/DMarketResellerAdmin/
├── manifest.json
├── README.md
├── DMarketResellerAdminServiceProvider.php
├── routes.php
├── Http/Controllers/DMarketResellerAdminController.php
└── Console/Commands/
    ├── ResellerTopupCommand.php
    └── ResellerCascadeRevokeCommand.php

plugins/DMarketResellerAdmin/frontend/
├── main.js
├── context.js
├── App.svelte
├── store/reseller-admin.svelte.js
└── components/
    ├── ResellerManagement.svelte
    ├── ResellerDetail.svelte
    ├── UnlockAdminSignerDialog.svelte
    └── RevokeCertDialog.svelte
```

Dialog unlock-nya lokal (bukan `kernel/components/dmarket/UnlockSignerDialog`)
karena cert_id admin tak prakonfigurasi — satu envelope per cert_id, dialog
harus menanyakannya.

Tidak ada migration/model sendiri — CLI maupun controller menulis lewat
`GovernanceIssuanceService` milik `packages/dmarket-licensing-kit` (dipasang
lewat `bootstrap/providers.php`, di luar `PluginManager`).
