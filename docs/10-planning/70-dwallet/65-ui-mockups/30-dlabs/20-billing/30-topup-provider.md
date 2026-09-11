# Mockup — Topup Provider (Sisi DLabs)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#fee-dlabs--gram-native-default-vs-mode-fiat-opsional).
> Rujukan:
> [`../../../40-network-and-issuer-fees.md`](../../../40-network-and-issuer-fees.md#dlabs-menarik-fiat--topup-provider-bukan-redemption-rutin).

Ini **sisi DLabs** dari top-up — cara DLabs menarik fiat operasional (gaji,
infrastruktur) **tanpa** redemption fisik rutin yang mahal. Mekanismenya: DLabs
menjual sebagian saldo `fine_mg` miliknya ke member yang memang mau menambah
kepemilikan emas, lewat **transfer intra-pool biasa** — bukan mint (tidak ada
allocation/reserve baru), bukan redemption (logam tidak keluar custody). Sisi
member yang **membeli** ada di
[`../../10-member/00-holder/120-topup-buy.md`](../../10-member/00-holder/120-topup-buy.md).
Efeknya: emas tetap di pool, permintaan gram sebagian terpenuhi dari saldo DLabs
alih-alih memicu deposit fisik baru — **mengurangi** churn mint. Ini **bukan
mekanisme protokol wajib**: pilihan bisnis DLabs, disepakati per pool lewat
governance proposal.

## Terbitkan `DlabsTopupQuote`

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Topup Provider (DLabs)         │
├──────────────────────────────────────────────────────────┤
│  Pool: Koperasi Bandung                                     │
│  Saldo DLabs tersedia: 203.000 fine mg                      │
│                                                            │
│  Tawarkan topup:                                           │
│  Jumlah (fine_mg_offered):  [ 50.000 ] mg                    │
│  Harga/gram:                [ Rp 1.848 ] ⌁ (referensi spot)  │
│  Currency:                  IDR                            │
│  Berlaku (valid_until):     [ 24 jam ]                       │
│                                                            │
│  ⌁ Harga referensi dari SpotPriceQuote — dasar wajar, bukan  │
│    dipatok sepihak. Ini penjualan saldo, BUKAN mint.        │
│                                                            │
│                              [ ✍ Terbitkan Quote → ]        │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: harga referensi `SpotPriceQuote` di sini dasar penetapan harga jual
(wajar/near-spot), bukan angka authoritative ledger — nilai yang benar-benar
berpindah tetap `fine_mg`. Jumlah dibatasi ≤ saldo DLabs di pool (tidak bisa
menjual yang tidak dimiliki). Penetapan harga lewat lelang dipertimbangkan tapi
ditunda untuk v1 (lihat rujukan).

## Menunggu pembayaran member

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Topup quote_tp_5521            │
├──────────────────────────────────────────────────────────┤
│  DlabsTopupQuote terbit · quote_tp_5521                     │
│  Ditawarkan: 50.000 mg @ Rp 1.848/mg · berlaku s/d 26 Jul   │
│                                                            │
│  Diambil member: Sari — 5.000 mg (Rp 9.240.000)             │
│  ⋯ Menunggu konfirmasi pembayaran fiat (bank/QRIS)           │
│                                                            │
│  ℹ Pola sama dengan FiatFeeQuote/PaymentReceipt: bayar dulu   │
│    off-ledger, baru DLabs sign transfernya.                 │
│                              [ Konfirmasi Pembayaran ]      │
╰──────────────────────────────────────────────────────────╯
```

## Konfirmasi bayar → sign transfer biasa

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Topup quote_tp_5521            │
├──────────────────────────────────────────────────────────┤
│  ✅ Pembayaran dikonfirmasi (payment ref …7788)              │
│                                                            │
│  DLabs ✍ sign transfer intra-pool biasa:                    │
│  ┌────────────────────────────────────────────────────┐  │
│  │  debit  DLabs   5.000 mg                              │  │
│  │  credit Sari    5.000 mg                              │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  🔒 TIDAK ada mint baru (tanpa allocation/reserve baru).     │
│  🔒 TIDAK ada logam fisik keluar custody — cuma label         │
│     kepemilikan di ledger pindah dari DLabs ke Sari.        │
│                                                            │
│  Saldo DLabs kini: 198.000 mg · DLabs dapat fiat operasional.│
│                              [ Kembali ke Topup ]           │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: block transfer ditampilkan eksplisit (debit DLabs / credit member)
untuk menegaskan ini transfer biasa, bukan mint/redemption. Dua badge 🔒
mengunci dua miskonsepsi utama (mint baru & logam keluar). Ini transfer
intra-pool — DLabs memang sign transfer wallet-nya sendiri seperti holder mana
pun, berbeda dari klaim "DLabs tidak sign transaksi intra-pool" yang berlaku
untuk transaksi **orang lain** (DLabs cuma penerima fee di situ).
