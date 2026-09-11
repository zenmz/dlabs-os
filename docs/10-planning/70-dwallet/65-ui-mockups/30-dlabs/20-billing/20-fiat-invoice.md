# Mockup — Fiat Invoice (Sisi DLabs Penerbit)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#fee-dlabs--gram-native-default-vs-mode-fiat-opsional).
> Rujukan:
> [`../../../40-network-and-issuer-fees.md`](../../../40-network-and-issuer-fees.md#2-fiat_issuer_batch--opsional).

⚠ Layar di folder ini **hanya relevan** kalau sebuah pool secara eksplisit
memilih mode opsional `fiat_issuer_batch` alih-alih default gram-native
([`10-fee-income.md`](10-fee-income.md)). Ini **sisi DLabs sebagai penerbit
invoice**; sisi issuer yang **membayar** ada di
[`../../20-pool/10-issuer/50-fee-billing-console.md`](../../20-pool/10-issuer/50-fee-billing-console.md).
Di mode ini fee **tidak** ikut credit `fine_mg` di block; ia berjalan di
`FeeBillingLedger` fiat paralel — accrual → checkpoint → invoice → receipt.
Karena default gram-native tidak punya konsep ini, layar ini sengaja diberi
banner "mode opsional" supaya tidak disangka jalur utama.

## Accrual checkpoint per issuer (mode opsional)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Fee Billing (Koperasi X, fiat) │
├──────────────────────────────────────────────────────────┤
│  ⚠ Mode fiat_issuer_batch (OPSIONAL) — pool ini memilih fiat  │
│                                                            │
│  FeeBillingCheckpoint — periode 19–25 Jul 2026               │
│  up_to_pool_sequence: 91.220                                │
│                                                            │
│  Accrued:     Rp 148.500  (58 transaksi)                     │
│  Invoiced:    Rp 0                                           │
│  Paid:        Rp 0                                           │
│  Outstanding: Rp 148.500                                     │
│                                                            │
│  ✓ accrual_root cocok dengan transaction root pool           │
│                              [ Terbitkan DlabsFeeInvoice → ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: fiat selalu integer minor unit (rupiah integer, tanpa float).
`accrual_root` wajib cocok transaction root pool sebelum invoice boleh terbit —
mismatch di sini adalah salah satu pemicu fee incident (mode fiat). Banner
"OPSIONAL" muncul persisten supaya operator sadar ini bukan default.

## Terbitkan `DlabsFeeInvoice`

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — DlabsFeeInvoice                │
├──────────────────────────────────────────────────────────┤
│  invoice_id:  inv_dl_2026-07-25                             │
│  issuer:      Koperasi X                                    │
│  currency:    IDR                                          │
│                                                            │
│  Gross:        Rp 148.500                                    │
│  Adjustment:   Rp 0                                          │
│  Net due:      Rp 148.500                                    │
│  Jatuh tempo:  1 Agu 2026                                    │
│                                                            │
│  ✍ DLabs_signature terisi · dikirim ke issuer                │
│  ℹ Issuer membayar di console-nya sendiri; DLabs menunggu     │
│    konfirmasi lalu menerbitkan receipt.                      │
│                              [ Kirim Invoice ]              │
╰──────────────────────────────────────────────────────────╯
```

## Terbitkan `FiatFeeSettlementReceipt`

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Settle Invoice                 │
├──────────────────────────────────────────────────────────┤
│  Pembayaran fiat dari issuer dikonfirmasi (payment ref …931) │
│                                                            │
│  ✅ FiatFeeSettlementReceipt diterbitkan — invoice settled    │
│    receipt_id:  recv_dl_9931                                 │
│    paid_minor:  Rp 148.500                                   │
│    ✍ DLabs_signature terisi                                  │
│                                                            │
│  ℹ Invoice/receipt tidak boleh dihapus/diedit diam-diam —     │
│    adjustment wajib signed DLabs + issuer.                   │
╰──────────────────────────────────────────────────────────╯
```

## Overdue → grace (fee incident mode fiat)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Fee Billing (Koperasi X, fiat) │
├──────────────────────────────────────────────────────────┤
│  ⚠ inv_dl_2026-07-10 OVERDUE — 4 hari lewat jatuh tempo      │
│                                                            │
│  Status: warning → grace period (3 hari tersisa)             │
│                                                            │
│  Jika grace habis tanpa bayar:                              │
│  • Mint/exchange baru issuer DIBEKUKAN                        │
│  • Transfer/redemption holder TETAP jalan (member tidak       │
│    terkunci karena masalah billing issuer)                   │
│                                                            │
│  ⛔ Overdue lewat grace = fee incident (mode fiat saja):       │
│    ../../../55-governance-recovery-operations.md#fee-incident │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: konsekuensi overdue sengaja membedakan issuer (dibekukan) vs holder
(tetap jalan) — member tidak boleh terkunci karena urusan billing issuer.
Overdue melewati grace masuk **fee incident khusus mode fiat**; default
gram-native tidak pernah punya state ini karena fee sudah lunas saat block
commit. Ini beda tegas dari kegagalan auto-renewal cert, yang **bukan** fee
incident (lihat [`10-fee-income.md`](10-fee-income.md) dan
[`../30-renewal-signer/00-renewal-dashboard.md`](../30-renewal-signer/00-renewal-dashboard.md)).
