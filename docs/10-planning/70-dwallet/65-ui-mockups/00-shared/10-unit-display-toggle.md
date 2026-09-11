# Komponen Bersama — Toggle Tampilan Gram ↔ Fiat

> Bagian dari klaster [`../README.md`](../README.md). Rujukan:
> [`../../40-network-and-issuer-fees.md`](../../40-network-and-issuer-fees.md#tampilan-gram-vs-fiat-unit-display).

Ini **komponen bersama**, bukan halaman berdiri sendiri — sama seperti
[`20-incident-banner.md`](20-incident-banner.md). Dipakai di semua layar yang
menampilkan `fine_mg`: dashboard holder, transfer, exchange, fee breakdown,
reserve monitoring, dan console operator mana pun yang memperlihatkan nilai
gram. Tiap layar yang memakainya cukup me-link ke sini, tidak menggambar ulang
aturannya.

## Aturan

- Toggle cuma mengubah **tampilan**, tidak pernah mengubah nilai yang disign
  atau dikirim ke issuer.
- Sumber konversi: `SpotPriceQuote` (harga per gram, sumber, timestamp) — murni
  display, **tidak pernah** masuk signed object.
- Beda dari `FiatFeeQuote` (dipakai kalau pool memilih mode fiat opsional
  `fiat_direct`) — itu authoritative dan membentuk kewajiban bayar riil, bukan
  sekadar tampilan.

## Komponen toggle

```text
┌─ Tampilkan dalam: ─────────────────┐
│  ( • ) Gram      (  ) Rupiah        │
└────────────────────────────────────┘
```

## Contoh pemakaian — saldo dashboard

```text
│   ╭────────────────────────────────────────────────────╮  │
│   │        5.230.000 fine mg          ≈ Rp 9.665.500      │  │
│   │        (harga spot: Rp 1.848/mg, 2 menit lalu)          │  │
│   ╰────────────────────────────────────────────────────╯  │
│                                    [ Gram ]  [ Rupiah ]      │
```

## Contoh pemakaian — fee breakdown transfer

```text
│  ┌─ Rincian fee ────────────────────────────────────────┐ │
│  │  Kirim                        1.000.000 fine mg        │ │
│  │  Fee issuer                       5.000 fine mg        │ │
│  │  Fee jaringan DLabs                3.500 fine mg        │ │
│  │      (≈ Rp 6.470 — estimasi tampilan, bukan tagihan)     │ │
│  │  ─────────────────────────────────────────────────    │ │
│  │  Total debit dari saldo kamu   1.008.500 fine mg       │ │
│  └────────────────────────────────────────────────────┘  │
```

Perhatikan: **tidak ada** baris "bayar Rp X ke DLabs" — fee sudah lunas sebagai
bagian debit gram di atas (mode default gram-native), bukan tagihan terpisah.

## Kalau harga spot basi/tidak tersedia

Toggle tidak boleh memblokir transaksi — nilai gram tetap sumber kebenaran.

```text
│  ⚠ Harga spot tidak tersedia — menampilkan gram saja.          │
│    (Tidak memengaruhi transaksi; fine_mg tetap akurat.)         │
```
