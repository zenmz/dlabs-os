# Billing — Mockup Console Fee & Fiat Operasional DLabs

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** Layar di folder ini dibayangkan sebagai **console
> back-office DLabs** — bukan window pool, bukan Root CA. State lain dirujuk ke
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md).

Folder `20-billing/` adalah sudut pandang **DLabs sebagai penerima fee & penyedia
likuiditas fiat operasional**. DLabs punya wallet mode `asset_credit` di tiap
pool (`WalletBindingCert` seperti member lain) — fee network mengalir ke situ
gram-native, atomic, tanpa invoice. Console ini menampilkan income itu,
mem-publish rate card (`DlabsFeePolicy`), menangani mode fiat opsional
(`fiat_issuer_batch`) kalau suatu pool memilihnya, dan menjual sebagian saldo
gram DLabs sebagai top-up untuk menarik fiat operasional. Prinsip yang dijaga di
seluruh folder: **fee default gram-native**, **spot price tidak pernah masuk
perhitungan fee authoritative**, dan **DLabs tidak sign transaksi intra-pool** —
ia cuma penerima kredit + penerbit policy/invoice/quote.

## Daftar file (4 layar billing)

| # | File | Isi |
|---|---|---|
| 1 | [`00-fee-policy-publish.md`](00-fee-policy-publish.md) | Publikasi & versioning `DlabsFeePolicy` (signed, ditetapkan sepihak DLabs): formula `fixed_fine_mg`/`basis_points_of_amount`, rounding, `policy_hash`, cutover per sequence. |
| 2 | [`10-fee-income.md`](10-fee-income.md) | Income gram-native `asset_network_fee` per pool — credit mengalir atomic tanpa invoice, riwayat credit. |
| 3 | [`20-fiat-invoice.md`](20-fiat-invoice.md) | Mode opsional `fiat_issuer_batch` sisi DLabs (penerbit): `DlabsFeeInvoice`, `FiatFeeSettlementReceipt`, overdue. |
| 4 | [`30-topup-provider.md`](30-topup-provider.md) | Terbitkan `DlabsTopupQuote` — jual saldo gram DLabs untuk tarik fiat operasional via transfer biasa (bukan mint/redemption). |

## Prinsip yang dipegang semua layar di sini

- **Gram-native default, fiat cuma opsi.** `asset_credit` adalah default — tidak
  ada billing cycle. Mode fiat (`fiat_issuer_batch`) cuma ada kalau pool memilih.
- **Fee deterministik dari `fine_mg`.** `basis_points_of_amount` dihitung dari
  `fine_mg` transaksi, bukan estimasi fiat spot — dua verifier dapat angka sama.
- **Spot price murni tampilan.** Angka Rupiah di UI selalu estimasi via
  `SpotPriceQuote`, tidak pernah masuk objek fee authoritative.
- **DLabs tidak sign transaksi harian.** Di billing DLabs cuma penerima kredit +
  penerbit policy/invoice/quote — bukan penanda tangan `TransactionIntent`.
