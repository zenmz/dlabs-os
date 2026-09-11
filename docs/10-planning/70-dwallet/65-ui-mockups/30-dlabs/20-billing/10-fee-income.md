# Mockup — Income Fee Gram-Native (Sisi DLabs)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#fee-dlabs--gram-native-default-vs-mode-fiat-opsional).
> Rujukan:
> [`../../../40-network-and-issuer-fees.md`](../../../40-network-and-issuer-fees.md#1-asset_credit--default).

Ini **sisi DLabs** dari default gram-native — kebalikan console issuer di
[`../../20-pool/10-issuer/50-fee-billing-console.md`](../../20-pool/10-issuer/50-fee-billing-console.md)
yang melihat fee dari kacamata pool. Di mode `asset_credit` (default), fee DLabs
di-credit sebagai `fine_mg` (role `asset_network_fee`) langsung ke wallet DLabs,
atomic di block yang sama dengan transaksinya — **tidak ada invoice, tidak ada
accrual, tidak ada payment rail**. Karena itu layar ini murni **read-only
income view**: DLabs tidak menagih apa pun, cuma melihat kredit yang sudah
mengalir. DLabs memegang gram ini persis seperti holder mana pun (klaim
`fine_mg` di `PoolLedger`, dijamin invariant reserve yang sama) — bukan lewat
mekanisme khusus.

## Ringkasan income per pool

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Fee Income (gram-native)       │
├──────────────────────────────────────────────────────────┤
│  Mode default asset_credit — fee lunas atomic tiap block    │
│  Tidak ada invoice / accrual / jatuh tempo.                 │
│                                                            │
│  Income per pool (fine mg, minggu ini):                     │
│  ┌────────────────────────────────────────────────────┐  │
│  │ Koperasi Bandung     203.000 mg   (≈ Rp 375.150) ⌁     │  │
│  │ Koperasi Perak Solo   88.400 mg   (≈ Rp 163.540) ⌁     │  │
│  │ Koperasi Emas Blitar  41.200 mg   (≈ Rp  76.220) ⌁     │  │
│  └────────────────────────────────────────────────────┘  │
│  Total:  332.600 fine mg                                    │
│                                                            │
│  ⌁ Angka Rupiah = estimasi tampilan via SpotPriceQuote,     │
│    bukan nilai authoritative. Ledger tetap fine_mg.         │
│                              [ Buka Koperasi Bandung → ]    │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: setiap estimasi Rupiah ditandai `⌁` + catatan tegas "bukan
authoritative" — konsisten aturan keras `SpotPriceQuote` murni tampilan. Tidak
ada tombol "tagih" di mana pun: gram-native tidak punya siklus billing.

## Riwayat credit satu pool

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Fee DLabs (Koperasi Bandung)   │
├──────────────────────────────────────────────────────────┤
│  Mode: asset_credit (default) — tidak ada invoice/accrual   │
│  Wallet DLabs di pool ini: 203.000 fine mg  (⌁ ≈ Rp 375.150) │
│                                                            │
│  Riwayat credit (role: asset_network_fee):                  │
│  ┌────────────────────────────────────────────────────┐  │
│  │ tx_9f3a…  transfer   +3.500 mg   policy v4   25 Jul   │  │
│  │ tx_8e21…  exchange   +1.800 mg   policy v4   25 Jul   │  │
│  │ tx_7d10…  mint      +12.000 mg   policy v4   24 Jul   │  │
│  │ tx_6c04…  transfer   +2.500 mg   policy v4   24 Jul   │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ℹ Tiap credit menempel di block transaksinya (atomic) —     │
│    DLabs tidak sign transaksi ini, cuma penerima kredit.    │
│                              [ Verifikasi vs policy_hash ]   │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: tiap baris menyebut `policy` yang dipakai supaya credit bisa
di-recompute deterministik dari `fine_mg` transaksi + `policy_hash` (tombol
Verifikasi). Ini menegaskan verifikasi **pasif** DLabs: kebenaran fee dicek
setelah fakta terhadap policy yang sudah ditandatangani, bukan dengan ikut
menandatangani transaksi.

## Rekonsiliasi di `ReserveLiabilityCheckpoint`

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Rekonsiliasi Fee (Bandung)     │
├──────────────────────────────────────────────────────────┤
│  Checkpoint chk_2026-07-25-1800                             │
│                                                            │
│  Fee credit terekap DLabs:   203.000 mg                     │
│  Recompute dari ledger+policy: 203.000 mg   ✓ cocok          │
│  Saldo DLabs masuk total_liability_fine_mg:  ✓               │
│  eligible_reserve ≥ total_liability (coverage 100%):  ✓       │
│                                                            │
│  ℹ Penyimpangan di sini masuk kategori FEE INCIDENT           │
│    (../../../55-governance-recovery-operations.md#fee-incident).│
│    Klaim DLabs dijamin invariant reserve yang sama seperti    │
│    holder mana pun — tidak lebih lemah, tidak istimewa.       │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: layar ini menutup lingkaran verifikasi pasif — recompute fee vs
ledger jadi titik rekonsiliasi resmi tiap checkpoint. Ketidakcocokan
(asset-credit fee ≠ `policy_hash`/`fine_mg` seharusnya) memicu **fee incident**,
bukan diselesaikan diam-diam.
