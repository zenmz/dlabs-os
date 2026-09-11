# DLotte — Arisan Digital via DWallet — Index

> **Status: DESAIN KONSEPTUAL v1 — belum diimplementasikan.** DLotte adalah
> plugin arisan digital yang setorannya memakai gram logam (`fine_mg`) lewat
> rel transfer DWallet, bukan fiat. Aplikasi sengaja minimalis: hanya
> mengakomodir grup, keanggotaan, status setoran per putaran, dan eksekusi
> transfer rilis ke pemenang — seluruh keputusan "berat" (urutan giliran,
> siapa menang, sanksi telat) diserahkan penuh ke kesepakatan komunitas di
> luar logika aplikasi.

- **Tanggal mulai/revisi**: 2026-07-25
- **Pemicu**: kebutuhan arisan digital komunitas yang setoran & pencairannya
  terhubung langsung ke kepemilikan logam fisik, bukan sekadar pencatatan
  fiat.
- **Fondasi**: identity/trust, wallet, dan protokol transfer/redemption dari
  klaster [`../70-dwallet/README.md`](../70-dwallet/README.md), khususnya
  [`../70-dwallet/35-transaction-protocol.md`](../70-dwallet/35-transaction-protocol.md)
  (transfer intra-pool) dan
  [`../70-dwallet/50-redemption.md`](../70-dwallet/50-redemption.md)
  (redemption fisik/fiat).
- **Batas reuse**: DLotte **tidak** mendefinisikan ledger, asset spec, atau
  mekanisme redemption baru. Seluruh perpindahan `fine_mg` (setoran maupun
  rilis) adalah transfer intra-pool DWallet biasa; seluruh pencairan akhir
  (fisik/fiat) memakai flow redemption DWallet apa adanya. DLotte murni
  konsumen, bukan extension, dari DWallet — dan karena itu **blocked**
  sampai DWallet minimal punya wallet, transfer intra-pool, dan redemption
  yang berfungsi (lihat [`50-open-questions.md`](50-open-questions.md#gate)).

## Keputusan inti v1

1. Grup arisan boleh memilih **mode** (giliran tetap / undian / lelang),
   tetapi mode ini murni **label kesepakatan komunitas** — DLotte tidak
   menjalankan algoritma undian atau lelang apa pun, lihat
   [`10-group-and-mode.md`](10-group-and-mode.md#mode-label-bukan-logika).
2. Satuan setoran dan pencairan adalah `fine_mg`, dieksekusi sebagai
   transfer intra-pool DWallet standar — DLotte tidak punya unit atau
   ledger internal sendiri.
3. Keanggotaan grup arisan wajib subset member dari **satu pool DWallet
   yang sama** (saling dikenal/trusted sesuai TrustNet), bukan grup bebas
   lintas siapa saja — lihat
   [`10-group-and-mode.md`](10-group-and-mode.md#keanggotaan).
4. Tiap grup memilih satu `asset_spec_id` tetap (emas **atau** perak, tidak
   campur) sejak dibuat, konsisten dengan prinsip DWallet "bukan cross-asset
   marketplace" — lihat
   [`10-group-and-mode.md`](10-group-and-mode.md#asset-spec-per-grup).
5. Tiap putaran (`LotteRound`) melacak status setoran per anggota
   (paid/unpaid) dan berpindah status mengikuti state machine eksplisit;
   DLotte tidak menegakkan denda/penalti telat — itu murni urusan komunitas
   — lihat [`20-round-lifecycle.md`](20-round-lifecycle.md).
6. Setoran anggota adalah transfer intra-pool biasa ke wallet pribadi
   **collector** putaran itu (bendahara tetap atau bergantian sesuai
   kesepakatan grup). "Reserve/kunci" di level DLotte adalah **status
   pencatatan aplikasi**, bukan escrow atau penguncian kriptografis apa pun
   — collector tetap holder sah secara DWallet — lihat
   [`30-deposit-and-custody.md`](30-deposit-and-custody.md).
7. Setelah pemenang putaran disetujui (input manual, bukan otomatis),
   collector mengeksekusi **satu** transfer intra-pool berisi pot penuh ke
   wallet pemenang — lihat
   [`40-payout-and-partner-redemption.md`](40-payout-and-partner-redemption.md#rilis-ke-pemenang).
8. Pemenang bebas menentukan nasib saldo hasil arisan: tetap di wallet,
   redeem fiat, atau redeem fisik di community partner (toko emas). Toko
   emas berperan sebagai **custodian redeem point** — peran yang sudah ada
   di DWallet, DLotte tidak membuat role atau flow redemption baru — lihat
   [`40-payout-and-partner-redemption.md`](40-payout-and-partner-redemption.md#handoff-ke-redemption-dwallet).
9. Risiko "kredit bergilir" (anggota kabur setelah dapat giliran awal, atau
   collector kabur setelah menerima setoran) sengaja **tidak** dimitigasi
   secara teknis di v1 — ini batas desain sadar, bukan bug, konsisten
   dengan prinsip DWallet bahwa trust berasal dari komunitas identity-known,
   bukan dari jaminan kriptografis — lihat
   [`50-open-questions.md`](50-open-questions.md#risiko-residu).

## Urutan baca

| # | File | Ringkasan |
|---|---|---|
| 1 | [`00-overview.md`](00-overview.md) | Positioning, scope masuk/keluar, dan peta komponen relasi ke DWallet. |
| 2 | [`10-group-and-mode.md`](10-group-and-mode.md) | Struktur grup, keanggotaan, asset spec, dan mode sebagai label komunitas. |
| 3 | [`20-round-lifecycle.md`](20-round-lifecycle.md) | State machine putaran, status setoran per anggota, penentuan pemenang manual. |
| 4 | [`30-deposit-and-custody.md`](30-deposit-and-custody.md) | Mekanisme setoran, role collector, dan model custody trust-based. |
| 5 | [`40-payout-and-partner-redemption.md`](40-payout-and-partner-redemption.md) | Rilis pot ke pemenang dan handoff ke redemption DWallet/community partner. |
| 6 | [`50-open-questions.md`](50-open-questions.md) | Decision register, gate ketergantungan DWallet, risiko residu, dan next steps. |

## Bahasa normatif

- **WAJIB / DILARANG** = invariant keselamatan/integritas.
- **Default v1** = parameter awal yang boleh diubah lewat revisi desain
  berikutnya.
- **Gate** = pekerjaan/ketergantungan yang harus lulus sebelum implementasi
  dimulai.
