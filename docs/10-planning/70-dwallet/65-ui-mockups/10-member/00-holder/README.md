# Holder — Mockup Wallet Member Biasa

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** Semua layar di folder ini dibayangkan sebagai satu
> **window plugin DWallet** di personal workspace DLabsOS (rute `/`), mengikuti
> kontrak window manager yang sudah ada (frame ala macOS, drag titlebar, dock di
> bawah). State selain happy path tidak digambar ulang di tiap file — dirujuk ke
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md).

Folder `00-holder/` adalah sudut pandang **member biasa** — orang yang menyimpan,
mengirim, menukar, dan menebus saldo emasnya sendiri. Ia bukan issuer, bukan
governance, bukan operator DLabs: perannya murni sebagai pemilik satu atau
beberapa wallet di dalam satu pool. Dari kacamata dia, hampir semua kerja berat
(mint, sequencing block, settlement, validasi coverage) terjadi di balik layar
milik role lain; yang ia lihat cuma hasilnya (saldo bertambah/berkurang, status
transaksi, badge trust pool). Karena itu layar holder menonjolkan **kejelasan
identitas lawan transaksi** (owner + label, bukan pubkey mentah), **transparansi
fee gram-native**, dan **keamanan key lokal** (backup wajib, recovery via
guardian) — bukan kontrol operasional.

## Daftar file (16 layar holder)

| # | File | Isi |
|---|---|---|
| 1 | [`00-membership-join.md`](00-membership-join.md) | Gabung komunitas sebelum punya wallet: form profil, pilih 2 introducer, status endorsement (menunggu/ditolak/disetujui). |
| 2 | [`10-wallet-creation.md`](10-wallet-creation.md) | Stepper buat wallet pertama: pilih pool+introducer, generate key lokal, backup wajib + test restore, aktivasi saldo 0. |
| 3 | [`20-dashboard.md`](20-dashboard.md) | Beranda wallet: tab multi-wallet, saldo `fine_mg`, riwayat (termasuk entri "mint diterima"), reserve coverage ringkas, aksi utama. |
| 4 | [`30-directory-browse.md`](30-directory-browse.md) | Browse member lain di pool: cari, lihat profil, introducer chain, wallet yang terlihat pool. |
| 5 | [`40-add-wallet.md`](40-add-wallet.md) | Tambah wallet baru saat sudah member aktif — cukup tanda tangan sendiri + approval issuer, tanpa 2 introducer lagi. |
| 6 | [`50-pool-detail-root-ca.md`](50-pool-detail-root-ca.md) | Viewer detail pool + status Root CA (active / belum-disahkan / menjelang-expired / expired-isolated). |
| 7 | [`60-transfer-compose.md`](60-transfer-compose.md) | Susun transfer intra-pool: pilih recipient dari directory, jumlah, catatan. |
| 8 | [`65-transfer-fee-sign.md`](65-transfer-fee-sign.md) | Rincian fee gram-native + konfirmasi sign exact intent. |
| 9 | [`70-transfer-states.md`](70-transfer-states.md) | State non-happy transfer: `Queued` (issuer offline), `Rejected` (balance/signature/policy). |
| 10 | [`75-transaction-receipt.md`](75-transaction-receipt.md) | Detail `TransactionReceipt`: checkpoint, inclusion proof, signature. |
| 11 | [`80-exchange.md`](80-exchange.md) | Exchange lintas pool: quote, same Root CA vs beda Root CA, `commit_deadline`. |
| 12 | [`85-exchange-states.md`](85-exchange-states.md) | State non-happy exchange: `Expired` (quote lewat), `Aborted` (timeout/reject → unlock). |
| 13 | [`90-redemption.md`](90-redemption.md) | Redemption fisik/fiat, termasuk `Aborted`/dispute. |
| 14 | [`100-recovery-request.md`](100-recovery-request.md) | Device/spend key hilang: ajukan recovery, guardian quorum, cooling-off, binding baru. |
| 15 | [`110-direct-fee-payment.md`](110-direct-fee-payment.md) | Mode `fiat_direct` (OPSIONAL, bukan default) — bayar fee network langsung ke DLabs sebelum transaksi. |
| 16 | [`120-topup-buy.md`](120-topup-buy.md) | Beli saldo `fine_mg` dari DLabs (top-up provider) via transfer biasa — bukan mint, bukan redemption. |

## Peta rujukan bersama

- State machine lengkap (mermaid + tabel state→layar): [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md)
- Toggle tampilan gram↔fiat (fiat murni display): [`../../00-shared/10-unit-display-toggle.md`](../../00-shared/10-unit-display-toggle.md)
- Banner incident/suspension reusable: [`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md)
