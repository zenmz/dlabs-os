# Mockup — Bayar Fee Langsung ke DLabs (`fiat_direct`, OPSIONAL)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#fee-dlabs--gram-native-default-vs-mode-fiat-opsional).
> Rujukan: [`../../../40-network-and-issuer-fees.md`](../../../40-network-and-issuer-fees.md#3-fiat_direct--opsional).

⚠ **Mode OPSIONAL — bukan default.** Default DLabs sekarang gram-native
(`asset_credit`): fee langsung jadi `fine_mg` credit atomic di block transaksi,
dan holder **tidak pernah melihat layar ini** (rincian fee gram-native ada di
[`65-transfer-fee-sign.md`](65-transfer-fee-sign.md)). Layar di bawah hanya
muncul kalau **pool secara eksplisit memilih** mode `fiat_direct` — holder bayar
fee network langsung ke DLabs lewat payment rail eksternal sebelum transaksi
bisa commit.

Prinsip yang tidak boleh diregresi:

- **`FiatFeeQuote` authoritative & sekali pakai** — beda dari `SpotPriceQuote`
  (yang murni display di toggle unit,
  [`../../00-shared/10-unit-display-toggle.md`](../../00-shared/10-unit-display-toggle.md)).
  `FiatFeeQuote` membentuk kewajiban bayar riil; receipt-nya dilampirkan ke satu
  transaction intent dan **tidak bisa dipakai ulang**.
- **Ini jalur berbeda, bukan varian dari mode batch** (`fiat_issuer_batch`).
  Di sini holder yang bayar per transaksi, di muka; batch ditagih ke issuer
  belakangan.

## Langkah 1 — minta quote

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Bayar Fee Jaringan                       │
├──────────────────────────────────────────────────────────┤
│  Aksi: Transfer ke Budi Santoso                            │
│  (Pool ini memakai mode fiat_direct — fee network dibayar  │
│   ke DLabs sebelum transaksi commit.)                      │
│                                                            │
│  ┌─ FiatFeeQuote (signed DLabs) ────────────────────────┐ │
│  │  Quote ID: quote_dl_88213                             │ │
│  │  Currency: IDR                                        │ │
│  │  Amount:   Rp 2.500                                   │ │
│  │  Berlaku sampai: 25 Jul 2026 09:45 (15 menit)         │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ⚠ Ini kewajiban bayar riil (bukan estimasi tampilan       │
│    seperti toggle rupiah).                                 │
│                                                            │
│                              [ Bayar Sekarang → ]          │
╰──────────────────────────────────────────────────────────╯
```

## Langkah 2 — bayar via payment rail eksternal

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Bayar Fee Jaringan                       │
├──────────────────────────────────────────────────────────┤
│  Metode:  ( • ) Transfer Bank    (  ) QRIS                 │
│                                                            │
│  Rp 2.500 ke rekening DLabs Payment Rail                   │
│  Kode referensi: PAY-88213                                 │
│                                                            │
│  ⋯ Menunggu konfirmasi pembayaran…                         │
│                                                            │
│  Quote berlaku 12 menit lagi. Kalau lewat, minta quote     │
│  baru — quote lama tidak bisa dipakai.                     │
╰──────────────────────────────────────────────────────────╯
```

## Langkah 3 — receipt diterima → lanjut transaksi

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Bayar Fee Jaringan                       │
├──────────────────────────────────────────────────────────┤
│  ✅ FiatFeePaymentReceipt diterima                          │
│                                                            │
│  receipt_id: receipt_dl_44120                              │
│  Sudah dilampirkan ke transaction intent kamu              │
│  (fiat_fee_refs).                                          │
│                                                            │
│  ⚠ Receipt ini cuma bisa dipakai SEKALI — tidak bisa       │
│    dipakai ulang untuk transaksi lain. Kalau transaksi     │
│    ini batal, receipt hangus dan perlu quote+bayar baru.   │
│                                                            │
│                              [ Lanjutkan Transfer → ]      │
╰──────────────────────────────────────────────────────────╯
```

## Catatan UX

- **Tegaskan ini opsional & non-default** di header layar, supaya holder pool
  gram-native tidak bingung kenapa mereka tidak pernah melihatnya.
- **Bedakan `FiatFeeQuote` dari `SpotPriceQuote`.** Yang ini otoritatif dan
  sekali pakai; yang di toggle unit murni tampilan dan tidak pernah masuk objek
  signed. Menyamakannya adalah regresi konsep.
- **Sifat sekali-pakai ditulis eksplisit** — holder harus paham receipt terikat
  ke satu intent, dan batalnya transaksi berarti bayar ulang.
- Sisi issuer/DLabs untuk mode batch (`fiat_issuer_batch`) yang ditagih
  belakangan ada di
  [`../../30-dlabs/20-billing/20-fiat-invoice.md`](../../30-dlabs/20-billing/20-fiat-invoice.md)
  dan [`../../20-pool/10-issuer/50-fee-billing-console.md`](../../20-pool/10-issuer/50-fee-billing-console.md)
  — jalur berbeda dari layar direct ini.
