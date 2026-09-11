# DMarket — Overview, Peran, dan Scope

> Bagian dari klaster [`README.md`](README.md).
>
> **Catatan cakupan (2026-08-06):** dokumen ini menjelaskan DMarket **vertikal
> lisensi** — yang sudah dibangun. Sejak DMarket diputuskan jadi ekosistem
> jual-beli P2P yang juga menampung barang fisik, positioning menyeluruh +
> vertikal kedua ada di [`02-ecosystem-concept.md`](02-ecosystem-concept.md).
> Isi di bawah tetap akurat untuk jalur lisensi; baca "vertikal lisensi" tiap
> kali tertulis "DMarket" secara umum.

## DMarket itu apa

DMarket adalah plugin DLabsOS untuk:

- menampilkan katalog core/plugin/widget berlisensi;
- mengirim order langsung ke admin atau reseller lewat P2P;
- membantu admin/reseller memverifikasi transfer manual dan menerbitkan lisensi;
- menerima, mengimpor, dan menampilkan status lisensi di device buyer;
- menerima/verify/install artifact plugin/widget publisher-signed;
- mengelola delegasi reseller, kuota, top-up, revoke, dan migrasi device.

DMarket **bukan** pihak yang memproses uang. Transfer dan verifikasi pembayaran
tetap terjadi di luar sistem, lalu operator menekan **Approve** secara manual.

DMarket adalah **system plugin protected**: shipped bersama core, gratis, tetap
tersedia dalam restricted shell, dan tidak dapat di-uninstall lewat DSystem oleh
user biasa. Tanpa ini user dapat menghapus satu-satunya UI recovery lisensi.

## Kenapa bukan website terpisah

Order melibatkan banyak pembeli berbeda — sekilas bertentangan dengan aturan
*"single-user, localhost, no multi-tenancy"* project. Penyelesaiannya: DMarket
adalah satu plugin yang sama, terpasang di setiap instalasi DLabsOS. Setiap
instalasi tetap satu user; cert yang dipegang menentukan mode lokalnya:

| Mode | Siapa | Kemampuan |
|---|---|---|
| **Admin** | Pemegang `OperationalSignerCert` | Kelola katalog, approve order siapa saja, top-up/revoke reseller, request operasi root. |
| **Reseller** | Pemegang `ResellerCert` | Approve order untuk produk, periode, dan kuota yang didelegasikan. |
| **Buyer** | Instalasi tanpa cert issuer | Browse katalog, ajukan order, terima/lihat/migrasikan lisensi. |

Satu instance bisa memegang lebih dari satu peran (mis. admin juga buyer), tetapi
UI memisahkan workspace per mode supaya aksi privileged tidak tercampur.

## Peta komponen

```mermaid
flowchart TB
    Root["Root Council M-of-N<br/>cold governance keys"]
    Ops["Operational Admin Signer<br/>hot + machine-bound"]
    Reseller["Reseller Signer<br/>hot + machine-bound"]
    Buyer["Buyer Device<br/>iroh node pubkey"]
    Catalog["Signed Catalog<br/>validated MarketStore"]
    Package["Signed PackageRelease<br/>P2P blob / mirror"]
    Orders["Encrypted Order/Delivery<br/>P2P direct + relay"]
    Ledger["License Forest<br/>validated LicenseStore"]
    Kernel["Kernel ctx.license<br/>local verifier/cache"]

    Root -->|OperationalSignerCert| Ops
    Root -->|ResellerCert| Reseller
    Catalog --> Buyer
    Package --> Buyer
    Buyer -->|order| Orders
    Orders --> Ops
    Orders --> Reseller
    Ops -->|signed issue/renew/migrate| Ledger
    Reseller -->|signed issue/renew/migrate| Ledger
    Ledger --> Kernel
    Kernel -->|entitlement| Buyer
```

## Yang DMarket/lisensi ini bukan

- Bukan blockchain permissionless, mining, proof-of-work, atau token.
- Bukan payment gateway, escrow, invoice automation, atau pajak/accounting engine.
- Bukan DRM keras yang tahan attacker dengan akses root/debugger ke device.
- Bukan server lisensi pusat yang harus selalu online.
- Bukan marketplace publik anonymous; buyer/vendor saling dial by key. (Vertikal
  marketplace 2026-08-06 memperluas *siapa* yang boleh jadi vendor — listing
  self-signed tanpa cert — tapi **tidak** membuatnya anonim: tiap listing tetap
  terikat identitas endpoint yang bisa didial. Lihat
  [`52-marketplace/00-listing-and-seller.md`](52-marketplace/00-listing-and-seller.md).)
- Bukan pengganti source protection. Distribusi source premium dibahas terpisah
  di [`.dlabs/php-source-loader/`](../../../.dlabs/php-source-loader/README.md); lisensi menentukan
  hak pakai, loader mengurangi redistribusi casual.

## Scope v1

**Masuk:**

- lisensi core lifetime;
- lisensi plugin/widget lifetime atau subscription;
- Root M-of-N + operational signer + reseller delegation;
- kuota/top-up/revoke reseller;
- signed catalog;
- order P2P + payment manual + approve manual;
- issue, renew, revoke, migrate device;
- ledger forest per-issuer direplikasi P2P;
- verifikasi offline dan runtime gating lewat `ctx.license`;
- key wrapping machine-id + passphrase.
- signed package release + artifact delivery/install plugin/widget.

**Keluar:**

- pembayaran otomatis/crypto/fiat gateway;
- refund otomatis;
- floating license / concurrent-seat license;
- satu lisensi untuk banyak device;
- web storefront publik;
- anonymous reseller/buyer;
- HSM/TPM/Secure Enclave native;
- hard anti-tamper/anti-debug/anti-clock-rollback.

## Properti desain

| Properti | Jaminan |
|---|---|
| Verifikasi tanpa server pusat | Cert + ledger disimpan lokal dan diverifikasi ke root set yang di-bake. |
| Satu lisensi satu device | `node_pubkey` ada dalam entitlement signed. |
| Reseller tidak bebas menjual apa pun | Product scope, kind, max term, expiry, quota ada dalam `ResellerCert`. |
| Key reseller bocor tak unlimited | Kuota + counter monoton + revoke + fork detection. |
| Multi-issuer bisa bekerja paralel | Masing-masing append ke chain sendiri; tak rebutan index global. |
| Root compromise tidak identik laptop hilang | Root M-of-N dingin; laptop harian hanya operational signer. |
| Revoke tidak menghapus histori | Event immutable; state efektif dimaterialisasi dari event valid. |
| CRDT conflict tidak menentukan lisensi | Key content-addressed immutable; canonicality dari signature/domain rules. |
| Reseller tidak dapat menyisipkan package | Artifact harus cocok hash + signature release signer terpisah. |
