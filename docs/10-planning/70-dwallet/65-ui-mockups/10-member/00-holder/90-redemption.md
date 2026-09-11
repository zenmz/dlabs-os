# Mockup — Redemption Fisik & Fiat (Sisi Holder)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#redemption).
> Rujukan: [`../../../50-redemption.md`](../../../50-redemption.md#physical-redemption-holder),
> [`../../../50-redemption.md`](../../../50-redemption.md#dari-klaim-pecahan-fungible-ke-bar-fisik-diskrit).

Redemption adalah titik holder mengubah klaim `fine_mg` menjadi logam fisik
(atau fiat lewat buyback issuer). Dari sisi holder, alurnya melewati state
`Requested → Locked → Approved → Fulfilled → Committed`, dengan cabang
`Aborted` sebelum fulfillment.

Prinsip yang tidak boleh diregresi:

- **Saldo holder adalah klaim `fine_mg` fungible atas pooled lots**, bukan bar
  serial tertentu. Holder tidak berhak atas serial spesifik — hanya atas
  `fine_mg` dari `asset_spec` itu. Redemption menjembatani klaim fungible ini ke
  bentuk fisik yang **diskrit**.
- **Setelah `Fulfilled` (bukti handover ada), order tidak bisa unlock biasa** —
  hanya jalur dispute/incident.
- **Fiat handling fee tidak masuk persamaan fine mass**; handling fee logam
  masuk sebagai credit ke payee.

## Physical redemption — form (state `Requested`)

Holder memilih jumlah, bentuk (`redemption_form` dari `AssetSpec`), dan metode
terima. Wallet menampilkan gross debit, handling fee, dan net fisik.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Redemption Fisik                         │
├──────────────────────────────────────────────────────────┤
│  Wallet:  Utama · Komunitas Bandung                        │
│                                                            │
│  Jumlah:  [ 1.000.000 ] fine mg          [ Gram ] [ Rupiah ]│
│  Bentuk:  [ Koin 1 gram                        ▾ ]         │
│  Metode:  ( ) Ambil di custodian   (•) Kirim ke alamat    │
│  Alamat:  [ Jl. Contoh No. 12, Bandung           ]        │
│                                                            │
│  ┌─ Rincian ────────────────────────────────────────────┐ │
│  │  Gross debit                1.000.000 fine mg         │ │
│  │  Handling fee (fabrikasi)       3.000 fine mg         │ │
│  │  Net fisik diterima           997.000 fine mg         │ │
│  │                               (≈ 0,997 gram)          │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Minimum redemption: 500.000 fine mg  ✓ terpenuhi          │
│                                                            │
│                    [ Batal ]   [ 🔒 Tanda Tangan & Kirim ] │
╰──────────────────────────────────────────────────────────╯
```

### Klaim pecahan fungible → bentuk diskrit

Kalau `fine_mg` holder tidak jatuh pas ke kelipatan bentuk diskrit, wallet
menawarkan dua pilihan yang dipublikasikan pool policy (bukan pembulatan
diam-diam):

```text
│  ⚠ 1.000.000 fine mg tidak pas ke kelipatan Koin 1 gram    │
│    setelah handling. Pilih:                                 │
│                                                            │
│    (•) Fabrikasi — cetak bentuk pas dgn jumlahmu           │
│        (+ fabrication fee, lihat rincian di atas)          │
│    ( ) Residual — ambil bentuk diskrit terbesar yg muat,   │
│        sisa tetap sebagai fine_mg di wallet                │
│                                                            │
│  Custodian memenuhi dari lot pool mana pun yang cukup —    │
│  kamu tidak berhak atas bar/serial tertentu.               │
```

`delivered_fine_mg` = fine mass fisik yang benar-benar keluar; liability &
reserve turun tepat sebesar itu — coverage holder lain tidak terganggu karena
tidak ada bar yang tersegregasi atas nama siapa pun.

## Status berjalan (`Locked → Approved → Fulfilled`)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Redemption #RD-2026-0142                 │
├──────────────────────────────────────────────────────────┤
│  Requested ✓ → Locked ✓ → Approved ● → Fulfilled ○ → Commit ○│
│                                                            │
│  ✓ Issuer memvalidasi member + balance (redemption_lock)   │
│  ✓ Custodian memilih lot: lot_2026-07-25-004               │
│  ⋯ Menjadwalkan pengiriman…                                │
│                                                            │
│  Estimasi tiba: 2–4 hari kerja                             │
│                                                            │
│  ⚠ Belum final — saldo terkunci, belum burn.               │
│                                                            │
│                              [ Batalkan Order ]            │
╰──────────────────────────────────────────────────────────╯
```

## `Fulfilled → Committed` (selesai)

`FulfillmentReceipt` ditandatangani penerima (holder) + custodian; issuer
lalu append `redemption_commit` dan liability turun sebesar `delivered_fine_mg`.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Redemption #RD-2026-0142                 │
├──────────────────────────────────────────────────────────┤
│  ✅ Committed — 997.000 fine mg keluar dari custody         │
│                                                            │
│  FulfillmentReceipt:                                        │
│  ✓ Ditandatangani penerima (kamu)                          │
│  ✓ Ditandatangani custodian                                │
│                                                            │
│  Saldo wallet berkurang sesuai gross debit (1.000.000).    │
│                                                            │
│                              [ Lihat Receipt → ]           │
╰──────────────────────────────────────────────────────────╯
```

## Fiat redemption (buyback eksternal)

Alternatif: issuer membeli kembali dalam fiat. Pembayaran langsung
member↔issuer (bukan lewat ledger logam); burn commit setelah payment final.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Redemption Fiat                          │
├──────────────────────────────────────────────────────────┤
│  Jumlah:  [ 1.000.000 ] fine mg                            │
│                                                            │
│  ┌─ Quote issuer ───────────────────────────────────────┐ │
│  │  Currency: IDR                                        │ │
│  │  Gross: Rp 1.850.000    Spread: 1,2%                  │ │
│  │  Net diterima: Rp 1.827.800                           │ │
│  │  Berlaku sampai: 25 Jul 2026 10:15                    │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Pembayaran langsung member↔issuer (bukan lewat ledger     │
│  logam). Burn commit setelah payment final.               │
│                                                            │
│                    [ Batal ]   [ Terima Quote ]           │
╰──────────────────────────────────────────────────────────╯
```

## `Aborted` — cancel/timeout sebelum fulfillment

```text
│  ✕ Order dibatalkan — kunci dilepas (redemption_unlock).   │
│    Saldo kembali tersedia sepenuhnya.                      │
```

Setelah `Fulfilled` (bukti handover ada), order **tidak bisa** unlock biasa —
lost/damaged delivery mengikuti custody incident flow, dan kalau issuer gagal
setelah handover, recovery quorum finalisasi memakai pre-authorized order +
fulfillment proof (lihat
[`../../../50-redemption.md`](../../../50-redemption.md#abortdispute)).

## Catatan UX

- **Net fisik ≠ gross debit** selalu ditampilkan jelas — holder harus paham
  handling fee memotong logam yang diterima.
- **Fungible, bukan serial.** UI menegaskan holder tidak memilih bar tertentu;
  custodian memenuhi dari lot mana pun yang cukup.
- **Toggle rupiah** pada redemption fisik murni display; nilai yang disign
  `fine_mg` ([`../../00-shared/10-unit-display-toggle.md`](../../00-shared/10-unit-display-toggle.md)).
  Pada redemption fiat, angka rupiah adalah quote issuer otoritatif — beda hal.
- Sisi issuer (validasi + burn) di
  [`../../20-pool/10-issuer/40-redemption-validate.md`](../../20-pool/10-issuer/40-redemption-validate.md);
  sisi custodian (handover fisik) di
  [`../../20-pool/40-custodian/30-redemption-fulfillment.md`](../../20-pool/40-custodian/30-redemption-fulfillment.md).
- DLabs meredeem fee credit gram-native-nya lewat flow yang **sama persis** ini
  (`purpose: asset_fee_redemption`) — tidak ada shortcut admin; sisi billing
  DLabs di [`../../30-dlabs/20-billing/10-fee-income.md`](../../30-dlabs/20-billing/10-fee-income.md).
