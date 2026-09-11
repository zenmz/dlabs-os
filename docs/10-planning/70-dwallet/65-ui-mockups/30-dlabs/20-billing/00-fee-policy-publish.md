# Mockup — Publikasi & Versioning `DlabsFeePolicy`

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#fee-dlabs--gram-native-default-vs-mode-fiat-opsional).
> Rujukan:
> [`../../../40-network-and-issuer-fees.md`](../../../40-network-and-issuer-fees.md#dlabsfeepolicy--publikasi-dan-wewenang).

Layar ini adalah tempat DLabs menetapkan **rate card**-nya. `DlabsFeePolicy`
**bukan** Root CA cert — ia tidak mengesahkan kepercayaan network, cuma
mendeklarasikan tarif. Karena itu nominal/formula fee **ditetapkan sepihak
DLabs**, tidak butuh ratifikasi pool (sama seperti provider mana pun menetapkan
tarifnya sendiri) — yang jadi wewenang pool cuma **memilih mode settlement**
(gram-native vs fiat opsional), bukan angkanya. Poin desain yang dijaga keras di
layar ini: formula `basis_points_of_amount` dihitung dari **`fine_mg` transaksi
itu sendiri**, bukan dari estimasi fiat spot — sehingga fee sepenuhnya
deterministik dan dua verifier mana pun dapat angka sama dari ledger +
`policy_hash`.

## Susun policy baru

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — DlabsFeePolicy (Draf)          │
├──────────────────────────────────────────────────────────┤
│  Ditetapkan sepihak DLabs · tidak butuh ratifikasi pool     │
│                                                            │
│  Action:    ( ) mint   (•) transfer   ( ) exchange           │
│                                                            │
│  Formula:                                                   │
│  ( ) fixed_fine_mg           [        ] mg                   │
│  (•) basis_points_of_amount  [ 25 ] bps  (0,25% dari fine_mg) │
│      dihitung dari fine_mg transaksi — BUKAN estimasi fiat.  │
│                                                            │
│  Batas:   min [ 500 ] mg      max [ 50.000 ] mg              │
│  Rounding: (•) fine_mg_ceil ( ) floor ( ) nearest            │
│  Payer:    ( ) issuer   (•) sender   ( ) depositor           │
│                                                            │
│  Cutover:  effective_from_sequence [ 128.400 ]              │
│            (nomor sequence ledger pool, bukan tanggal)       │
│  Supersedes: policy_transfer_v3                             │
│                                                            │
│                              [ Pratinjau Hash → ]          │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: toggle formula menegaskan input `basis_points_of_amount` berbasis
`fine_mg`, dan **tidak ada** opsi `basis_points_of_spot_estimate` (draf lama itu
sengaja ditinggalkan — lihat rujukan). Cutover pakai `effective_from_sequence`,
bukan tanggal kalender, supaya deterministik terhadap urutan block. `rounding`
wajib eksplisit karena ikut menentukan `fine_mg` final.

## Pratinjau deterministik + `policy_hash`

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Pratinjau Policy                │
├──────────────────────────────────────────────────────────┤
│  transfer · 25 bps · min 500 · max 50.000 · ceil · payer=sender│
│                                                            │
│  Contoh perhitungan (deterministik, tanpa spot):            │
│  ┌────────────────────────────────────────────────────┐  │
│  │ transfer 1.000.000 mg → fee = ceil(1.000.000×0,0025)  │  │
│  │                             = 2.500 mg                 │  │
│  │ transfer   100.000 mg → fee = ceil(250) = 500 mg (min) │  │
│  │ transfer      8 g     → fee = 20.000 mg (< max, aman)  │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  policy_hash:  9c1f…a3   (dihitung dari field di atas)       │
│  ℹ Estimasi Rupiah TIDAK ditampilkan di sini — fee ini       │
│    authoritative gram-native, bukan angka tampilan.         │
│                                                            │
│                              [ Kembali ]  [ Tanda Tangani → ]│
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: pratinjau memakai beberapa nominal untuk menunjukkan `min`/`max`/
`rounding` bekerja. Estimasi fiat sengaja **tidak** muncul di sini (beda dari
layar income yang boleh estimasi tampilan) — untuk menegaskan policy ini objek
authoritative, bukan display.

## Tanda tangani & publikasikan versi

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Publikasi Policy               │
├──────────────────────────────────────────────────────────┤
│  ✅ policy_transfer_v4 ditandatangani DLabs & dipublikasikan   │
│                                                            │
│  version:        v4                                        │
│  supersedes:     policy_transfer_v3                         │
│  effective_from: sequence 128.400                          │
│  policy_hash:    9c1f…a3                                    │
│  DLabs_signature: ✍ terisi                                  │
│                                                            │
│  Direplikasi lewat DocStore ke semua pool; DlabsBillingCert  │
│  active_fee_policy_refs kini menunjuk v4.                    │
│                                                            │
│  ℹ Pool tidak meratifikasi angka ini. Yang bisa pool ubah     │
│    lewat governance cuma MODE settlement, bukan tarif.       │
│                              [ Lihat Riwayat Versi ]        │
╰──────────────────────────────────────────────────────────╯
```

## Riwayat versi (rantai supersede)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Riwayat DlabsFeePolicy         │
├──────────────────────────────────────────────────────────┤
│  transfer:                                                  │
│  ● v4  25 bps   from seq 128.400   ✍   ← aktif              │
│  │ v3  30 bps   from seq  96.100   ✍                        │
│  │ v2  fixed 3.500 mg   from seq 40.000                     │
│  ○ v1  fixed 3.000 mg   from seq 0 (genesis)               │
│                                                            │
│  ℹ Versi lama tidak dihapus — commit historis tetap dinilai   │
│    dengan policy yang berlaku pada sequence-nya (auditable).  │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: riwayat merantai `supersedes_policy_ref` supaya siapa pun bisa
mengaudit tarif yang berlaku pada sequence tertentu — versi lama immutable, sama
prinsip histori-tak-dihapus di seluruh DWallet.
