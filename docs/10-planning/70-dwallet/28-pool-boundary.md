# Batas Pool — Domain Sequencing Issuer, Bukan Lokasi Brankas

> Bagian dari klaster [`README.md`](README.md).

## Definisi

**Pool** = kombinasi `(issuer_id, asset_spec_id, ledger_epoch)` dengan:

- satu TrustDirectory member/wallet;
- satu issuer sequencer;
- satu policy set;
- satu liability ledger;
- sejumlah `ReserveAllocation` yang menjadi backing.

Pool **bukan** brankas. Banyak issuer dapat memakai custody network yang sama,
dan satu custodian dapat memegang lot untuk banyak pool. Pemisahan ini menghapus
kontradiksi draf awal yang kadang menyebut issuer sebagai pemegang fisik dan di
bagian lain menyebut seluruh logam ada di brankas sentral.

## Intra-pool

- Holder menandatangani intent.
- Sender/recipient binding di-resolve ke member identity yang dikenal pool.
- Issuer memvalidasi balance bebas, account sequence, policy, certificate,
  checkpoint minimum, serta member/directory rules.
- Issuer men-sequence transaksi ke canonical pool ledger.
- DLabs root tidak menandatangani tiap transaksi.

“Intra-pool auto-diakui” berarti **cukup issuer certificate + holder signature +
issuer sequencing**, bukan berarti issuer boleh memindahkan saldo tanpa holder.

## Lintas-pool

Exchange diperlukan bila `issuer_id` berubah. V1 hanya mengizinkan jika:

- `asset_spec_id` sama;
- **`custody_network_id` sama** — "kompatibel" di v1 berarti identik, karena
  reallocation hanya memindah backing di dalam satu custody network tanpa
  perpindahan fisik; cross-network exchange belum didukung (lihat
  [`47-pool-exchange-store.md`](47-pool-exchange-store.md#docstore-sebagai-transport));
- reserve allocation dapat direalokasi secara operasional;
- kedua issuer aktif;
- global settlement service tersedia.

Cross-custodian atau cross-asset tidak dipaksakan ke protokol yang sama. Keduanya
membutuhkan settlement fisik/market yang berbeda dan tetap out of scope v1.

## Availability

Setiap pool adalah domain kegagalan sendiri:

- issuer offline → transfer baru di pool itu queued/tertunda;
- issuer suspended → mint/spend baru ditolak;
- jaringan P2P terputus → holder masih dapat membaca receipt/checkpoint lokal,
  tetapi tidak mendapat finality baru;
- DLabs settlement offline → transfer intra-pool tetap dapat berjalan, exchange
  lintas-pool berhenti;
- (pool ber-bond) quorum finality-monitor tak tercapai → transfer intra-pool
  yang masih di bawah `exposure_cap_fine_mg` tetap berjalan, tapi spend baru
  yang menaikkan `at_risk` melewati cap tertahan (fail-closed), dan **seluruh**
  `SettlementCommit` lintas-pool berhenti (bukan cuma yang besar) — lihat
  [`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint)
  §Mode degradasi untuk detail lengkap dan jalur refund `exchange_unlock`.

Ini federated, bukan fully decentralized: tidak ada server pusat tunggal untuk
operasi harian, tetapi tiap pool tetap memiliki sequencer berwenang.

Federasi ini bukan tanpa otoritas sama sekali — keanggotaannya tetap disahkan
satu **Root CA** (DLabs). Lihat
[`20-trust-architecture.md`](20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool)
untuk detail. Pool yang genesis-nya tidak disahkan Root CA tetap bisa berjalan
secara teknis, tetapi terisolasi: tidak ada `SettlementCommit` yang
menghubungkannya ke pool mana pun di dalam network.

## Concurrency

Append issuer wajib serial per pool. Implementasi memakai durable transaction
lock/database transaction, bukan sekadar mutex process. Request yang sama harus
idempotent melalui `intent_id`; dua request berbeda dari account yang sama harus
urut melalui `account_seq`.
