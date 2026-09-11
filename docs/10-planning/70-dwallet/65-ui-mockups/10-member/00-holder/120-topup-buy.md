# Mockup — Beli Topup dari DLabs (Sisi Member)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#transfer-intra-pool).
> Rujukan: [`../../../40-network-and-issuer-fees.md`](../../../40-network-and-issuer-fees.md#dlabs-menarik-fiat--topup-provider-bukan-redemption-rutin).

Cara member menambah kepemilikan emas dengan **membeli saldo `fine_mg` milik
DLabs** yang sudah ada di pool — DLabs menjualnya untuk menarik fiat operasional
tanpa redemption fisik rutin. Ini **sisi member** (pembeli) saja; sisi DLabs
yang menerbitkan quote ada di
[`../../30-dlabs/20-billing/30-topup-provider.md`](../../30-dlabs/20-billing/30-topup-provider.md)
dan tidak digambar di sini.

Prinsip yang tidak boleh diregresi (jangan salah bingkai):

- **Ini transfer intra-pool biasa**, bukan mint dan bukan redemption. Tidak ada
  `fine_mg` baru diciptakan; tidak ada logam fisik berpindah. Hanya label
  kepemilikan di ledger yang pindah dari wallet DLabs ke wallet member.
- **Bukan mekanisme wajib protokol DWallet** — ini pilihan bisnis DLabs,
  disepakati per pool lewat governance proposal.
- Karena hasilnya transfer biasa, settlement-nya mengikuti state machine
  transfer intra-pool (receipt + inclusion proof,
  [`75-transaction-receipt.md`](75-transaction-receipt.md)).

## Langkah 1 — lihat quote & pilih jumlah

Member membuka `DlabsTopupQuote` yang berlaku (diterbitkan sisi DLabs), lalu
memilih berapa `fine_mg` yang mau dibeli. Harga per gram referensi dari
`SpotPriceQuote`.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Topup dari DLabs                         │
├──────────────────────────────────────────────────────────┤
│  ┌─ DlabsTopupQuote ────────────────────────────────────┐ │
│  │  Tersedia:  50.000 fine mg                            │ │
│  │  Harga:     Rp 1.848/mg                               │ │
│  │             → Rp 92.400.000 untuk semua               │ │
│  │  Berlaku sampai: 26 Jul 2026 09:00                    │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Jumlah dibeli: [ 5.000 ] fine mg   (≈ Rp 9.240.000)      │
│                                          [ Gram ] [ Rupiah ]│
│                                                            │
│  ℹ Kamu membeli saldo emas milik DLabs di pool ini —       │
│    bukan mencetak emas baru. Setelah bayar, DLabs akan     │
│    mengirim transfer biasa ke wallet-mu.                   │
│                                                            │
│                    [ Batal ]   [ Bayar via Bank/QRIS → ]  │
╰──────────────────────────────────────────────────────────╯
```

## Langkah 2 — bayar fiat ke DLabs

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Topup dari DLabs                         │
├──────────────────────────────────────────────────────────┤
│  Metode:  ( • ) Transfer Bank    (  ) QRIS                 │
│                                                            │
│  Rp 9.240.000 untuk 5.000 fine mg                          │
│  Kode referensi: TOP-5521                                  │
│                                                            │
│  ⋯ Menunggu konfirmasi pembayaran oleh DLabs…              │
│                                                            │
│  ⚠ Saldo emasmu belum bertambah. DLabs akan sign transfer  │
│    setelah pembayaran dikonfirmasi.                        │
╰──────────────────────────────────────────────────────────╯
```

## Langkah 3 — DLabs sign transfer biasa (bukan mint)

Setelah pembayaran dikonfirmasi, DLabs menandatangani **transfer intra-pool
biasa** dari wallet-nya ke wallet member. Hasil akhirnya committed dengan receipt
seperti transfer lain.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Topup dari DLabs                         │
├──────────────────────────────────────────────────────────┤
│  ✅ Pembayaran dikonfirmasi DLabs                           │
│                                                            │
│  ↓ Diterima dari DLabs        +5.000 fine mg               │
│  ✅ Committed & Checkpointed                                │
│                                                            │
│  🔒 Ini transfer intra-pool biasa:                         │
│     • TIDAK ada mint baru                                  │
│     • TIDAK ada logam fisik berpindah                      │
│     • cuma label kepemilikan di ledger yang pindah         │
│       dari DLabs ke kamu                                   │
│                                                            │
│                              [ Lihat Receipt → ]           │
╰──────────────────────────────────────────────────────────╯
```

## Bukan mekanisme wajib

```text
│  ℹ Topup provider bukan bagian protokol DWallet — ini       │
│    pilihan bisnis DLabs, disepakati lewat governance        │
│    proposal per pool. Lihat governance proposal pool-mu.    │
```

## Catatan UX

- **Bingkai "beli saldo yang sudah ada", bukan "cetak emas".** Ini yang
  membedakan topup dari mint — penting supaya member tidak salah paham bahwa
  pool menambah liability.
- **Saldo baru bertambah setelah committed**, bukan saat bayar — sama seperti
  transfer lain, ack bukan bukti (lihat
  [`75-transaction-receipt.md`](75-transaction-receipt.md)).
- **Toggle rupiah** di layar pilih jumlah: harga topup (`DlabsTopupQuote`)
  adalah harga jual riil DLabs, sedangkan konversi tampilan `fine_mg` lain tetap
  murni display ([`../../00-shared/10-unit-display-toggle.md`](../../00-shared/10-unit-display-toggle.md)).
- Beda tegas dari redemption ([`90-redemption.md`](90-redemption.md), member
  menukar `fine_mg` jadi fisik/fiat) dan dari mint (menciptakan `fine_mg` baru
  dari deposit fisik) — topup tidak menyentuh keduanya.
