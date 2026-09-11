# Mockup — Fee Billing Console (Sisi Issuer)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#fee-dlabs--gram-native-default-vs-mode-fiat-opsional).
> Rujukan: [`../../../40-network-and-issuer-fees.md`](../../../40-network-and-issuer-fees.md).

Ini **console operator/issuer**, bukan window holder. Sisi DLabs (yang
menerbitkan invoice pada mode fiat) ada di
[`../../30-dlabs/20-billing/20-fiat-invoice.md`](../../30-dlabs/20-billing/20-fiat-invoice.md).

Default DLabs adalah **gram-native atomic** (`asset_credit`): fee sudah lunas di
tiap block, **tidak ada billing cycle sama sekali** — operator cuma perlu
melihat log fee credit yang mengalir otomatis. Mode `fiat_issuer_batch` bersifat
**opsional** dan hanya muncul kalau pool secara eksplisit memilihnya lewat
governance proposal.

## Default gram-native — tanpa invoice/accrual

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Fee DLabs (koperasi-bandung.id)│
├──────────────────────────────────────────────────────────┤
│  Mode: asset_credit (default) — tidak ada invoice/accrual  │
│                                                            │
│  Fee DLabs terkumpul minggu ini: 203.000 fine_mg           │
│  (≈ Rp 375.150, estimasi tampilan via SpotPriceQuote)      │
│                                                            │
│  ┌─ Riwayat credit terakhir (log, bukan tagihan) ───────┐ │
│  │ tx_9f3a…  transfer   +3.500 fine_mg   25 Jul          │ │
│  │ tx_8e21…  exchange   +1.800 fine_mg   25 Jul          │ │
│  │ tx_7d10…  mint      +12.000 fine_mg   24 Jul          │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Tidak ada tombol "bayar" — fee lunas atomic saat commit.  │
╰──────────────────────────────────────────────────────────╯
```

> ⚠ Layar-layar di bawah **hanya** relevan kalau pool memilih mode opsional
> `fiat_issuer_batch`. Di default gram-native, tidak satupun muncul.

## Mode opsional `fiat_issuer_batch` — accrual checkpoint

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Fee Billing (fiat_issuer_batch)│
├──────────────────────────────────────────────────────────┤
│  FeeBillingCheckpoint — periode: 19-25 Jul 2026            │
│                                                            │
│  Accrued:     Rp 148.500   (58 transaksi)                  │
│  Invoiced:    Rp 0                                         │
│  Paid:        Rp 0                                         │
│  Outstanding: Rp 148.500                                   │
│                                                            │
│  ✓ Accrual root cocok dengan transaction root pool         │
│    (up_to_pool_sequence #48.180)                           │
╰──────────────────────────────────────────────────────────╯
```

## Invoice masuk dari DLabs

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — DlabsFeeInvoice               │
├──────────────────────────────────────────────────────────┤
│  Invoice:  inv_dl_2026-07-25   (dari DLabs)               │
│                                                            │
│  Gross:        Rp 148.500                                  │
│  Adjustment:   Rp 0                                        │
│  Net due:      Rp 148.500                                  │
│  Jatuh tempo:  1 Agu 2026                                  │
│                                                            │
│  Sumber tagihan (sisi DLabs) →                             │
│    [ Fiat invoice ](../../30-dlabs/20-billing/20-fiat-invoice.md) │
│                                                            │
│                                       [ Bayar Sekarang ]   │
╰──────────────────────────────────────────────────────────╯
```

## Setelah bayar

```text
│  ✅ FiatFeeSettlementReceipt diterima — invoice settled.    │
│    receipt_id: recv_dl_9931   paid: Rp 148.500             │
```

## Overdue → grace → suspend

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Fee Billing (overdue)          │
├──────────────────────────────────────────────────────────┤
│  ⚠ Invoice inv_dl_2026-07-10 OVERDUE — 4 hari lewat tempo. │
│                                                            │
│  Status: warning → grace period (3 hari tersisa)           │
│                                                            │
│  Kalau tidak dibayar sebelum grace habis:                  │
│    ⛔ Mint/exchange baru DIBEKUKAN                           │
│    ✓  Transfer/redemption holder TETAP jalan               │
│       (member tidak terkunci karena billing issuer)        │
│                                                            │
│                                       [ Bayar Sekarang ]   │
╰──────────────────────────────────────────────────────────╯
```

## Catatan UX

- **Default = nyaris kosong secara sengaja**: kalau pool pakai gram-native,
  console fee cuma log read-only — tidak ada tombol bayar, tidak ada tenggat.
  Jangan menampilkan UI invoice yang bikin operator mengira ada yang harus
  dibayar padahal fee sudah lunas atomic.
- **Batas suspend jelas**: overdue membekukan **mint/exchange baru** saja;
  transfer/redemption holder tetap jalan — masalah billing issuer tidak boleh
  mengunci member. UI harus menegaskan pemisahan ini.
- **Fiat selalu integer minor unit** (rupiah bulat), tidak pernah float; angka
  gram di default boleh diberi estimasi fiat lewat `SpotPriceQuote`, tapi itu
  murni tampilan — bukan kewajiban bayar.
- **Accrual root cocok transaction root** ditampilkan sebagai gate audit — kalau
  tidak cocok, itu fee incident, bukan sekadar selisih pembukuan.
