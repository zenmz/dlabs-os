# Setoran dan Model Custody

> Bagian dari klaster [`README.md`](README.md).

## Custody trust-based, bukan escrow

Setoran anggota adalah **transfer intra-pool DWallet biasa**
(lihat
[`../70-dwallet/35-transaction-protocol.md`](../70-dwallet/35-transaction-protocol.md))
dari wallet anggota ke wallet pribadi collector putaran itu. Tidak ada
mekanisme escrow, multisig, atau penguncian spend-authority apa pun di
DWallet maupun DLotte untuk dana ini.

Ini pilihan desain sadar (lihat [`README.md`](README.md#keputusan-inti-v1)
poin 6): collector tetap **holder sah** atas dana tersebut secara DWallet
begitu transfer committed — sama seperti holder wallet mana pun, sesuai
prinsip DWallet "pengeluaran saldo diotorisasi signing key holder" (lihat
[`../70-dwallet/05-design-invariants.md`](../70-dwallet/05-design-invariants.md)).
DLotte tidak dan tidak bisa menahan kunci spend collector.

## Apa artinya "reserve/kunci" di DLotte

"Reserve" atau "kunci setoran" yang disebut dalam konteks arisan **bukan**
istilah protokol DWallet — itu adalah **status pencatatan aplikasi**:

```text
DepositRecord {
  round_id,
  member_id,
  status: unpaid | paid,
  tx_ref,           # intent_id / receipt dari transfer intra-pool DWallet
  paid_at
}
```

`status = paid` murni label bookkeeping DLotte begitu DLotte memverifikasi
`tx_ref` sudah committed di DWallet — tidak ada efek apa pun terhadap
saldo, spend-authority, atau state DWallet itu sendiri.

## Alur setoran

1. Anggota membuka putaran aktif grupnya di DLotte, melihat
   `nominal_per_periode_fine_mg` dan `collector_account_id` tujuan.
2. Anggota membuat dan sign transfer intra-pool biasa ke
   `collector_account_id` lewat wallet DWallet-nya sendiri (flow transfer
   standar, tidak ada UI transfer khusus di DLotte).
3. Setelah transfer committed dan menghasilkan receipt, DLotte mencatat
   `tx_ref` tersebut dan menandai `DepositRecord.status = paid`.
4. DLotte **tidak** menginisiasi atau menandatangani transfer atas nama
   anggota — DLotte hanya membaca hasil transaksi yang sudah terjadi di
   DWallet.

## Risiko yang secara sadar tidak dimitigasi

- Collector dapat membelanjakan setoran yang terkumpul sebelum putaran
  dirilis ke pemenang — tidak ada penguncian teknis yang mencegah ini.
- Tidak ada jaminan collector benar-benar mengeksekusi transfer rilis
  (lihat [`40-payout-and-partner-redemption.md`](40-payout-and-partner-redemption.md))
  setelah pemenang disetujui.

Kedua risiko ini didokumentasikan sebagai batas desain v1, bukan bug —
lihat [`50-open-questions.md`](50-open-questions.md#risiko-residu). Mitigasi
(kalau diperlukan di masa depan) berupa pemilihan collector yang paling
dipercaya komunitas — bukan solusi teknis di level protokol.
