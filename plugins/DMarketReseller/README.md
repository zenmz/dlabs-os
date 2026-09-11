# DMarket Reseller

Portal operasional DMarket untuk peran **Reseller** (pemegang `ResellerCert`
hasil delegasi root): jual (publish offer), kotak order masuk dari buyer,
kuota, pelanggan & lisensi yang diterbitkan reseller ini (renew/migrasi/
revoke), serta identitas signer lokal. Rencana arsitektur lengkap ada di
[`docs/10-planning/50-dmarket/`](../../docs/10-planning/50-dmarket/README.md).

**Berhenti jadi prototipe mock 2026-08-06** — semua aksi memanggil service
nyata.

## Kenapa plugin terpisah dari DMarket & panel admin

Keputusan arsitektur (ADR-337, [`docs/ADR.md`](../../docs/ADR.md)):
setiap role DMarket (Buyer/Admin/Reseller) adalah **paket plugin sendiri** —
bukan mode-switch dalam satu shell.

## Tidak ada aturan bisnis kedua di sini

Controller plugin ini murni glue HTTP. Order lewat `OrderService`, lifecycle
lisensi lewat `LicenseIssuanceService`, publikasi offer lewat
`CatalogPublishService` — service yang **persis sama** dipakai jalur admin
(`DMarketOrderApproval`/`DMarketCatalog`). Yang membedakan reseller dari admin
hanyalah **cert & key penandatangan**, bukan kode dengan aturan sendiri
(25-reseller-delegation.md). Kuota, scope produk, kind, dan batas term
ditegakkan verifier/pipeline server; cek serupa di layar Approve hanya
pra-terbang agar operator tahu lebih awal.

Vault key: `reseller/{cert_id}` + `KeyEnvelope::ROLE_RESELLER` — sengaja tidak
berbagi slot dengan operational signer.

## Alur pakai

1. **Buat key** (Setelan → Unlock/Buat Key): membuat envelope ber-passphrase,
   menampilkan `holder_pubkey`.
2. **Kirim pubkey ke admin** — admin menerbitkan `ResellerCert` lewat root
   ceremony (`DMarketGovernance`/Pendaftaran Key, `cert_type=reseller`,
   sertakan `holder_pubkey`). Tunggu cert tiba lewat feed governance.
3. **Terbitkan offer** (halaman Jual): pilih produk dari katalog terverifikasi,
   tetapkan harga & masa berlaku. **Tanpa langkah ini kotak order tak akan
   pernah terisi** — buyer hanya bisa memesan dari `VendorOffer` terverifikasi
   di MarketStore.
4. **Kotak Order**: accept (instruksi bayar dikirim privat lewat mailbox) →
   buyer lapor bayar → Verifikasi & Terbitkan (konsumsi 1 kuota, LicenseBundle
   dikirim ke buyer).
5. **Pelanggan & Lisensi**: renew (subscription), migrasi device, revoke.

## Yang SENGAJA tidak ada

- **"Minta Top-up"** — tak ada protokol permintaan reseller→admin. Top-up
  adalah AuthorityEvent yang diterbitkan admin di mesin lain; channel-nya harus
  mailbox P2P yang belum dibangun. Tombol yang cuma menambah baris "pending"
  lokal akan berbohong soal ada-tidaknya permintaan yang terkirim.
- **"Rotasi Endpoint"** — `SignerEndpointBinding` belum punya forest replikasi
  sendiri; binding hidup menempel pada offer, jadi rotasi = terbitkan offer baru.
- **"Tandai Masalah Bayar"** — `OrderStateMachine` tak punya transisi
  `payment_problem` yang bisa dipicu seller.
- **Ganti Passphrase / Test-unlock / Export Backup** — tersedia sebagai CLI
  (`key:rewrap`, `key:unlock`, `key:backup`); memindahkannya ke HTTP adalah
  keputusan keamanan tersendiri.

## Struktur

```
plugins/DMarketReseller/
├── DMarketResellerServiceProvider.php
├── routes.php
├── Http/Controllers/DMarketResellerController.php
├── manifest.json
└── README.md

plugins/DMarketReseller/frontend/
├── main.js · context.js · App.svelte
├── store/reseller.svelte.js
└── components/reseller/
    ├── DashboardPage.svelte · OffersPage.svelte · QuotaPage.svelte
    ├── OrderInbox.svelte + OrderDetail.svelte + ApproveIssue.svelte
    ├── CustomersLicenses.svelte + LicenseDetail.svelte + MigrateDevice.svelte + RevokeLicenseDialog.svelte
    ├── SettingsPage.svelte
    └── UnlockResellerSignerDialog.svelte
```

Read-model cert+kuota bukan milik plugin ini —
`DLabs\DMarketLicensingKit\Reseller\ResellerDirectory` di kit, dipakai bersama
`DMarketResellerAdmin` dari sisi berlawanan.

Dialog unlock-nya lokal (bukan `kernel/components/dmarket/UnlockSignerDialog`)
karena cert_id reseller tak pernah prakonfigurasi — dialog harus menanyakannya.

## Field manifest `protected`

`manifest.json` menandai `"protected": true` — plugin bawaan, tak boleh
di-uninstall user biasa. **Catatan implementasi**: field ini masih penanda;
`PluginManager`/`DSystemInventory` belum digeneralisasi membacanya.
