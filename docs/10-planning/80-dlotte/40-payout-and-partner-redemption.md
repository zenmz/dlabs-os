# Pencairan ke Pemenang dan Handoff Redemption

> Bagian dari klaster [`README.md`](README.md).

## Rilis ke pemenang

Setelah `LotteRound.status = WinnerAgreed`
(lihat [`20-round-lifecycle.md#winneragreed`](20-round-lifecycle.md#winneragreed)),
collector mengeksekusi **satu** transfer intra-pool biasa:

1. Collector membuka putaran, melihat `winner_member_id` dan
   `target_amount_fine_mg` (pot penuh).
2. Collector membuat dan sign transfer intra-pool standar dari wallet
   pribadinya ke wallet pemenang, sebesar `target_amount_fine_mg` — flow
   sama persis dengan transfer setoran biasa
   ([`../70-dwallet/35-transaction-protocol.md`](../70-dwallet/35-transaction-protocol.md)),
   tidak ada jenis transaksi baru.
3. Setelah committed, DLotte mencatat `tx_ref` rilis dan menandai
   `LotteRound.status = Released` lalu `Closed`.

DLotte tidak memverifikasi apakah jumlah yang ditransfer collector benar-
benar sama dengan `target_amount_fine_mg` di level protokol DWallet — itu
adalah tanggung jawab collector dan pengecekan komunitas (konsisten dengan
model custody trust-based, lihat
[`30-deposit-and-custody.md`](30-deposit-and-custody.md)). DLotte hanya
menampilkan nominal transfer aktual sebagai bagian dari riwayat putaran
untuk transparansi anggota.

## Tugas DLotte selesai di titik ini

Begitu pot sampai di wallet pemenang, **tugas DLotte terhadap putaran itu
selesai**. Apa pun yang dilakukan pemenang selanjutnya sepenuhnya di luar
DLotte:

- tetap menyimpan saldo `fine_mg` di wallet;
- redeem fiat (buyback eksternal);
- redeem fisik (ambil bentuk logam diskrit di custodian).

## Handoff ke redemption DWallet

Kalau pemenang memilih mencairkan, DLotte hanya menyediakan **pointer**
(mis. tombol "Redeem" yang membuka flow redemption DWallet dengan
`account_id` pemenang sudah terisi) ke flow yang sudah didefinisikan penuh
di
[`../70-dwallet/50-redemption.md`](../70-dwallet/50-redemption.md):

- `RedemptionOrder` dengan `purpose: holder_redemption`;
- state machine `Requested → Locked → Approved → Fulfilled → Committed`
  milik DWallet, tidak diduplikasi di sini;
- pilihan `mode: physical | fiat` ada di flow redemption itu sendiri, bukan
  di DLotte.

## Community partner sebagai redeem point

"Community partner" / toko emas dalam konteks arisan **adalah** peran
**custodian** yang sudah ada di DWallet (lihat
[`../70-dwallet/25-physical-verification.md`](../70-dwallet/25-physical-verification.md)
dan
[`../70-dwallet/20-trust-architecture.md`](../70-dwallet/20-trust-architecture.md)):
custodian yang dipilih pool sebagai lokasi fulfillment redemption fisik.
DLotte tidak mendefinisikan role, kontrak, atau UI baru untuk community
partner — cukup merujuk custodian yang sudah terdaftar di pool tempat grup
arisan itu berada.
