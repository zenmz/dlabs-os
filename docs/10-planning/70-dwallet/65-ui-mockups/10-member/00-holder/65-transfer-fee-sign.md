# Mockup — Rincian Fee & Tanda Tangan Transfer

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#transfer-intra-pool).
> Rujukan: [`../../../40-network-and-issuer-fees.md`](../../../40-network-and-issuer-fees.md#1-asset_credit--default),
> [`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#transfer-flow).

Layar kedua alur kirim, sesudah penerima dipilih di
[`60-transfer-compose.md`](60-transfer-compose.md). Di sini holder melihat
rincian debit lengkap lalu menandatangani *exact intent* (transisi
`Draft → Signed`). Yang ditandatangani adalah nilai `fine_milligram` bulat —
bukan angka rupiah.

Prinsip fee yang tidak boleh diregresi:

- **Fee issuer dan fee jaringan DLabs adalah dua entri gram-native terpisah**,
  bukan satu angka gabungan. Keduanya `fine_mg`, masuk sebagai credit atomic di
  block yang sama (mode default `asset_credit`,
  [`../../../40-network-and-issuer-fees.md`](../../../40-network-and-issuer-fees.md#1-asset_credit--default)).
- **Fiat hanya tampilan.** Angka rupiah di bawah fee DLabs adalah estimasi dari
  `SpotPriceQuote` — bukan tagihan terpisah, tidak pernah masuk objek yang
  disign. Aturannya di
  [`../../00-shared/10-unit-display-toggle.md`](../../00-shared/10-unit-display-toggle.md).

## Rincian fee (mode gram-native default)

Toggle Gram/Rupiah di kanan atas hanya mengganti cara angka ditampilkan; total
debit yang disign tetap dalam `fine_mg`.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Kirim · Utama (Komunitas Bandung)        │
├──────────────────────────────────────────────────────────┤
│  Kirim kepada:  👤 Budi Santoso                            │
│                 Wallet: Usaha · Pool: Komunitas Bandung    │
│                 Diperkenalkan oleh: Rani, Dedi             │
│                                                            │
│  Jumlah:        1.000.000 fine mg  (≈ 1 gram)              │
│                                          [ Gram ] [ Rupiah ]│
│                                                            │
│  ┌─ Rincian fee ────────────────────────────────────────┐ │
│  │  Kirim ke Budi                    1.000.000 fine mg    │ │
│  │  Fee issuer (koperasi-bandung)        5.000 fine mg    │ │
│  │  Fee jaringan DLabs                   3.500 fine mg    │ │
│  │      (≈ Rp 6.470 — estimasi tampilan, bukan tagihan)  │ │
│  │  ────────────────────────────────────────────────    │ │
│  │  Total debit dari saldo kamu      1.008.500 fine mg   │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Saldo tersedia: 5.230.000 fine mg → sisa 4.221.500       │
│                                                            │
│                    [ Batal ]  [ 🔒 Tanda Tangan & Kirim ]  │
╰──────────────────────────────────────────────────────────╯
```

Perhatikan: **tidak ada** baris "bayar Rp X ke DLabs". Fee sudah lunas sebagai
bagian debit gram di atas. Layar bayar-fiat-terpisah hanya muncul kalau pool
memilih mode opsional `fiat_direct` — itu dokumen lain
([`110-direct-fee-payment.md`](110-direct-fee-payment.md)), bukan default.

## Tampilan sesudah toggle ke Rupiah

Nilai gram tetap otoritatif; rupiah cuma cermin display.

```text
│  ┌─ Rincian fee (≈ estimasi, sumber SpotPriceQuote) ─────┐ │
│  │  Kirim ke Budi                        ≈ Rp 1.848.000  │ │
│  │  Fee issuer                              ≈ Rp 9.240   │ │
│  │  Fee jaringan DLabs                      ≈ Rp 6.470   │ │
│  │  ────────────────────────────────────────────────    │ │
│  │  Total (setara)                       ≈ Rp 1.863.710  │ │
│  │  Nilai yang ditandatangani tetap 1.008.500 fine mg    │ │
│  └────────────────────────────────────────────────────┘  │
```

## Layar tanda tangan (konfirmasi terakhir)

Menegaskan apa persisnya yang akan disign, sebelum spend key dipakai.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Konfirmasi Tanda Tangan                  │
├──────────────────────────────────────────────────────────┤
│  Kamu akan menandatangani intent ini:                      │
│                                                            │
│  ↑ Debit  1.008.500 fine mg  dari  Utama                   │
│  ↓ Credit 1.000.000 fine mg  ke    Budi Santoso (Usaha)    │
│    Fee issuer 5.000 + fee DLabs 3.500 fine mg              │
│                                                            │
│  intent_id  : intent_7b1c…  (tetap, dipakai untuk retry)   │
│  account_seq: 231           (berikutnya, dicek issuer)     │
│                                                            │
│  🔒 Spend key di device ini akan menandatangani nilai       │
│     fine_mg persis di atas — bukan angka rupiah.           │
│                                                            │
│                       [ Batal ]   [ Tanda Tangan ]         │
╰──────────────────────────────────────────────────────────╯
```

## Binding tidak valid / wallet suspended → tombol nonaktif

Kalau binding pengirim tidak ditemukan, suspended, atau signature directory
invalid, tombol tanda tangan **wajib** nonaktif — issuer akan menolak transfer
apa pun (lihat
[`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#validasi-issuer)).
Banner memakai komponen bersama
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md).

```text
│  ⚠ Wallet ini suspended — pengiriman dinonaktifkan.        │
│                          [ 🔒 Tanda Tangan & Kirim ] (disabled)
```

```text
│  ⛔ Issuer koperasi-bandung.id SUSPENDED — fork terdeteksi. │
│    Transaksi baru dihentikan sampai recovery epoch selesai. │
│                          [ 🔒 Tanda Tangan & Kirim ] (disabled)
```

## Catatan UX

- **Yang disign adalah `fine_mg`, selalu.** Rupiah tidak pernah jadi input
  jalur nilai; kalau `SpotPriceQuote` basi, transfer tetap boleh jalan dengan
  tampilan gram saja.
- **`intent_id` tetap** ditunjukkan supaya holder paham retry aman — mengirim
  ulang tidak menggandakan transfer (idempotent, lihat
  [`70-transfer-states.md`](70-transfer-states.md)).
- Sesudah tanda tangan, alur pindah ke pengiriman intent. Kalau issuer
  terjangkau → `Validating`; kalau tidak → `Queued`
  ([`70-transfer-states.md`](70-transfer-states.md)). Receipt final ada di
  [`75-transaction-receipt.md`](75-transaction-receipt.md).
