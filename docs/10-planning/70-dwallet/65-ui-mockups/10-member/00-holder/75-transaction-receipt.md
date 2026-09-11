# Mockup — Receipt & Proof Transaksi

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#transfer-intra-pool).
> Rujukan: [`../../../32-wallet-mechanism.md`](../../../32-wallet-mechanism.md#receipt),
> [`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#transfer-flow).

Layar detail yang dibuka dengan tap dari baris riwayat mana pun
(transfer/mint/exchange/redemption). Di sinilah holder melihat *bukti*
settlement, bukan sekadar status.

Prinsip yang tidak boleh diregresi: **desain menolak "ack tanpa proof".**
Status `Committed` cuma tampil setelah `TransactionReceipt` tervalidasi lokal —
inclusion proof cocok dengan checkpoint dan issuer signature valid. Pesan relay
atau network ack **bukan** bukti settlement.

## Committed & Checkpointed — receipt tervalidasi

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Detail Transaksi                         │
├──────────────────────────────────────────────────────────┤
│  ↑ Kirim ke Budi Santoso              −1.008.500 fine mg   │
│  ✅ Committed & Checkpointed                                │
│                                                            │
│  ┌─ TransactionReceipt ─────────────────────────────────┐ │
│  │  tx_id            : tx_9f3a…c21                       │ │
│  │  intent_id        : intent_7b1c…                      │ │
│  │  account_seq      : 231                               │ │
│  │  block_sequence   : 48231                             │ │
│  │  block_hash       : 0xa4e2…9c                         │ │
│  │  checkpoint_ref   : chk_2026-07-25-0912               │ │
│  │  inclusion_proof  : ✓ terverifikasi lokal             │ │
│  │  issuer_signature : ✓ valid (koperasi-bandung.id)     │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Rincian debit:                                            │
│   ↓ Budi Santoso              1.000.000 fine mg            │
│     Fee issuer                    5.000 fine mg            │
│     Fee jaringan DLabs            3.500 fine mg            │
│        (asset_network_fee · ≈ Rp 6.470 estimasi tampilan) │
│                                                            │
│                    [ Salin proof ]  [ Lihat di pool → ]    │
╰──────────────────────────────────────────────────────────╯
```

## Sebelum tervalidasi — ack jaringan saja (bukan committed)

Antara `Validating` dan `Committed`, wallet mungkin sudah menerima ack jaringan
tetapi belum menerima/memverifikasi receipt. UI **wajib** membedakan ini dari
`Committed` — status ditulis eksplisit sebagai "menunggu verifikasi", saldo
belum ditampilkan sebagai berpindah.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Detail Transaksi                         │
├──────────────────────────────────────────────────────────┤
│  ↑ Kirim ke Budi Santoso              (1.008.500 fine mg)  │
│  ⋯ Terkirim — menunggu verifikasi receipt dari issuer      │
│                                                            │
│  ┌────────────────────────────────────────────────────┐  │
│  │  intent_id       : intent_7b1c…                      │  │
│  │  inclusion_proof : ○ belum diterima                  │  │
│  │  issuer_signature: ○ belum diverifikasi              │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ⚠ Ack jaringan BUKAN bukti settlement. Saldo belum        │
│    dianggap berpindah sampai receipt di atas tervalidasi.  │
│                                                            │
│                                  [ Periksa status ⟳ ]      │
╰──────────────────────────────────────────────────────────╯
```

## Proof gagal diverifikasi — jangan tampilkan committed

Kalau inclusion proof tidak cocok checkpoint atau issuer signature invalid,
receipt **ditolak** — bukan diperlakukan sebagai committed. Ini bisa jadi
sinyal fork issuer; arahkan ke banner incident bersama.

```text
│  ⛔ Receipt tidak lolos verifikasi                          │
│    inclusion_proof tidak cocok dengan checkpoint pool.      │
│    Ini BUKAN transaksi committed. Jangan anggap selesai —   │
│    lihat status issuer (kemungkinan fork).                  │
```

Banner fork issuer selengkapnya di
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md).

## Catatan UX

- **`Committed` = ada proof.** Badge ✅ tidak pernah muncul tanpa inclusion
  proof ✓ dan issuer signature ✓ di kartu yang sama.
- **Fee ditampilkan terpisah** (issuer vs DLabs), konsisten dengan layar sign
  ([`65-transfer-fee-sign.md`](65-transfer-fee-sign.md)); rupiah tetap estimasi
  tampilan ([`../../00-shared/10-unit-display-toggle.md`](../../00-shared/10-unit-display-toggle.md)).
- **"Salin proof"** menyalin `TransactionReceipt` mentah supaya holder bisa
  arsip/verifikasi independen — receipt adalah bukti yang bisa dipegang holder,
  bukan cuma tampilan.
- Receipt exchange dan redemption punya bentuk berbeda (SettlementCommit /
  FulfillmentReceipt); layar ini adalah pintu detail generik yang menyesuaikan
  isi kartu per jenis transaksi. Lihat
  [`80-exchange.md`](80-exchange.md) dan [`90-redemption.md`](90-redemption.md).
