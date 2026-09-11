# Next Steps — Urutan Implementasi DMarket & Lisensi

> Bagian dari klaster [`README.md`](README.md). Keadaan yang sudah berjalan ada
> di [`../../00-reference/60-licensing.md`](../../00-reference/60-licensing.md);
> dokumen ini menyisakan fase yang **belum tuntas** beserta exit criteria-nya.
>
> **Dua trek.** Fase di bawah adalah **Trek A — vertikal lisensi**. Vertikal
> marketplace punya trek sendiri di akhir dokumen (**Trek B**), dan pemilik
> produk memilih urutan: **selesaikan jalur package Trek A dulu, marketplace/
> discovery menyusul.**

## Fase 5 — Runtime enforcement

Yang **benar-benar** tersisa: menyalakan `core_gate` (masih `false` di
`config/licensing.php`) dan memasang `RequireLicense` di route produksi —
sampai sekarang middleware itu belum terpasang di satu route produksi pun.

**Exit:** G7 lulus sebelum satu pun premium package nyata ditandai `required`.

## Fase 6 — DMarket buyer mode

Sisa scope:

- **seller selection/contact** — buyer masih memilih `seller-endpoint-id` manual
  lewat CLI; belum ada jalur pemilihan penjual di UI.
- **migrate request** — license center sudah ada, permintaan migrasi belum.

**Exit:** buyer journey end-to-end tanpa admin UI berhasil.

## Fase 7 — DMarket admin/reseller mode

UI operasional Admin adalah **plugin-plugin terpisah** (`DMarketGovernance`/
`DMarketCatalog`/`DMarketOrderApproval`/`DMarketResellerAdmin`/
`DMarketReleasePublishing`/`DMarketOps`), bukan satu shell "DMarketAdmin" —
lihat baris "⌁ Plugin granular per fungsi" di
[`60-decision-register.md`](60-decision-register.md). Fitur yang belum dibangun
di bawah tinggal dipetakan ke plugin mana masing-masing mendarat.

- hot-key unlock/status;
- payment verification notes/proof;
- catalog/offer publish;
- reseller cert/top-up/revoke/cascade console;
- quota/fork/velocity monitoring;
- root ceremony request/export/import UI (root signing tetap terpisah);
- **key registration inbox lewat P2P** di `DMarketOps` — fase "Ajukan" masih
  100% form lokal; kolom `dmarket_ops_signing_requests.source`
  (`local`/`p2p`) sudah disiapkan sebagai hook. Desain: holder generate keypair
  sendiri di desktopnya lalu kirim **PUBKEY SAJA** ke root computer via
  `ctx.p2p.mailbox` — detail di
  [`45-key-protection.md`](45-key-protection.md) §"Distribusi pubkey
  operational/reseller signer via P2P".

**UTANG yang sengaja dibiarkan:** `OrderService::accept()` masih tanpa guard
cert. Ia lapisan protokol bersama yang sengaja tak mengenal cert (menerima
`SigningKey`, bukan `cert_id`); menambah cek di sana menarik semantik lisensi ke
jalur yang juga dipakai vertikal barang. Akibat terburuk accept salah-cert
hanyalah `OrderAccepted` bertanda tangan keliru — bukan lisensi terbit — dan
filter inbox sudah membuat operator tak melihat order orang lain untuk di-accept.

**Insecure yang masih menyala:** fase "Terbitkan" di `DMarketOps` mengirim root
passphrase lewat HTTP, digerbangi `LICENSING_INSECURE_UI_BOOTSTRAP`. Fase
"Ajukan" tak menyentuh root sama sekali. Ini prototipe, bukan bentuk produksi.

**Exit:** G6 full + role/capability authorization tests lulus.

## Fase 8 — Package release & delivery

**Keputusan scope:** delivery byte berhenti di **verified + tersimpan** — sistem
menjamin byte-nya asli (hash + signature + cert) lalu menyimpannya
content-addressed. **Tidak** sampai self-update DLabsOS yang sedang berjalan;
itu fitur tersendiri dengan risiko tersendiri.

Sisa scope: **nol.** Pencabutan yang dulu tak menutup gerbang tanpa penjual
mengirim ulang bundle kini ditegakkan dari feed publik (ADR-361/ADR-362) — lihat
[`50-license/40-package-delivery.md`](50-license/40-package-delivery.md)
§"Pencabutan ditegakkan dari feed publik".

Batas kernel yang perlu dicatat: blob 1:1 dibatasi **64 MB** (`MAX_BLOB`) dan
tak punya resume di tengah transfer — putus = tarik ulang. Untuk artifact
sebesar paket plugin/widget ini memadai; artifact lebih besar butuh keputusan
tersendiri.

**Exit:** G7b lulus; reseller/mirror tidak dapat menyisipkan bytes berbeda.

## Fase 9 — Source protection integration

> Integrasi ini sengaja **dikunci** di sisi
> [`.dlabs/php-source-loader/`](../../../.dlabs/php-source-loader/README.md) —
> lihat [`90-roadmap-locked.md`](../../../.dlabs/php-source-loader/docs/90-roadmap-locked.md).
> Fase ini baru relevan kalau keputusan itu dibuka lagi.

- integrasi terukur ke `.dlabs/php-source-loader/` setelah verifier stabil;
- pastikan source loader tidak membuat trust path kedua.

**Exit:** frontend patch saja tidak membuka backend action; license revoke
menutup capability setelah sync.

## Fase 10 — Closed pilot

- root 2-of-3 nyata;
- satu operational admin;
- dua reseller dengan kuota kecil;
- buyer macOS/Windows/Linux;
- payment manual nominal kecil;
- offline/reinstall/migrate/revoke/fork drills;
- audit security dan usability.

**Exit:** G8 lulus tanpa critical/high finding dan tanpa exception ledger yang
belum bisa direkonsiliasi.

## Fase 11 — Commercial readiness

- final Terms/EULA/privacy notice/reseller agreement;
- refund, migration, support, sunset, and incident policy;
- accounting export + invoice/tax workflow eksternal;
- retention/purge/legal-hold controls;
- buyer terms/license-backup export.

**Exit:** G9 lulus. Penjualan nyata DILARANG sebelum fase ini selesai.

---

# Trek B — Vertikal Marketplace (barang fisik)

> Desain: [`52-marketplace/README.md`](52-marketplace/README.md).

## Fase M5 — Verified badge

- produk `dmarket-verified-seller` di katalog lisensi;
- `SellerBadgeCert` lewat `CertIssuanceCeremony` yang sudah ada;
- pencabutan lewat jalur revocation yang sudah ada;
- kebijakan pemeriksaan/pencabutan tertulis
  ([`55-policy-and-operations.md`](55-policy-and-operations.md)) — **gate
  sebelum badge pertama dijual**.

**Exit:** badge terbit, menyebar, terverifikasi node lain, dan pencabutan
benar-benar menghilangkannya dari tampilan.

---

## Ditunda setelah v1

- payment gateway/escrow/refund automation;
- floating/concurrent-seat/multi-device license;
- trusted time service;
- Secure Enclave/TPM/FIDO hardware key;
- public web storefront;
- automatic tax/invoice accounting;
- permissionless reseller discovery;
- hard anti-debug/anti-tamper DRM;
- source-decryption key delivery terikat entitlement.
