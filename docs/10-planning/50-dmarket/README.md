# DMarket — Ekosistem Jual-Beli P2P DLabsOS — Index

> **Status klaster (2026-08-06):** direstrukturisasi dari "DMarket & lisensi"
> jadi **kernel commerce + dua vertikal**. Vertikal lisensi sebagian besar
> **sudah terimplementasi**; vertikal marketplace masih **murni desain**.
> Konsep & batas tanggung jawab: [`02-ecosystem-concept.md`](02-ecosystem-concept.md).

- **Tanggal mulai/revisi**: 2026-07-25 (klaster lisensi) · 2026-08-06
  (restrukturisasi jadi ekosistem).
- **Pemicu awal**: pemilik produk ingin lisensi DLabsOS yang tak bergantung
  server pusat yang harus selalu online, dengan transaksi uang manual lewat
  penjual, dan jalur reseller.
- **Pemicu restrukturisasi**: DMarket diputuskan jadi platform jual-beli P2P
  yang juga menampung **barang fisik** antar peer, dengan pencarian penjual
  lewat P2P network.
- **Fondasi yang di-reuse** (baca dulu kalau menyentuh transport): CA komunitas
  + relay + pola sync P2P di [`../../00-reference/50-workspace/70-p2p/20-contacts-directory.md`](../../00-reference/50-workspace/70-p2p/20-contacts-directory.md) dan
  [`../../00-reference/50-workspace/70-p2p/20-contacts-directory.md`](../../00-reference/50-workspace/70-p2p/20-contacts-directory.md),
  plus fabric generik [`../30-p2p-mesh-fabric.md`](../30-p2p-mesh-fabric.md).
- **Batas reuse**: raw `DocStore`/`ctx.p2p.doc()` DILARANG jadi ledger/katalog
  authoritative (persist-before-validation). Dipakai store tervalidasi
  (`LicenseStore`/`MarketStore`), tapi tetap reuse iroh gossip, ALPN, relay,
  identity, dan pola catch-up `NeighborUp`.

## Peta klaster

**Kernel commerce** — dipakai kedua vertikal, file di root folder ini:

| # | File | Ringkasan |
|---|---|---|
| 1 | [`00-overview.md`](00-overview.md) | Positioning, peran/mode, peta komponen, scope. |
| 2 | [`02-ecosystem-concept.md`](02-ecosystem-concept.md) | **Mulai di sini** — dua vertikal, siapa boleh jualan, model pendapatan, batas tanggung jawab, sifat search P2P. |
| 3 | [`05-design-invariants.md`](05-design-invariants.md) | Invariant WAJIB/DILARANG: trust, ledger, key, privasi. |
| 4 | [`10-trust-chain.md`](10-trust-chain.md) | Rantai Root(multisig)→Operational/Reseller, verifikasi reverse, rotasi root. |
| 5 | [`15-threat-model.md`](15-threat-model.md) | Ancaman & mitigasi (key bocor, replay, fork, clock-tamper, spam/sybil marketplace). |
| 6 | [`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md) | Katalog signed, feed global vs feed per-penjual, search fan-out P2P. |
| 7 | [`35-order-protocol.md`](35-order-protocol.md) | Mailbox terenkripsi, skema order wire, alur order→approve→deliver. |
| 8 | [`38-reputation-and-trust-graph.md`](38-reputation-and-trust-graph.md) | `TradeReceipt`, skor lokal berbobot trust graph, anti-sybil. |
| 9 | [`45-key-protection.md`](45-key-protection.md) | Machine-id + passphrase KDF wrap lintas-OS, root multisig ceremony. |
| 10 | [`55-policy-and-operations.md`](55-policy-and-operations.md) | Terms, reseller agreement, refund/privasi/accounting, tanggung jawab penjual. |
| 11 | [`60-decision-register.md`](60-decision-register.md) | Decision register (locked), default v1, gate, risiko residu. |
| 12 | [`70-next-steps.md`](70-next-steps.md) | Urutan implementasi berfase dengan exit criteria. |

**Vertikal:**

| Folder | Isi | Status |
|---|---|---|
| [`50-license/`](50-license/README.md) | Lisensi DLabsOS: license forest, replikasi, reseller, lifecycle, package delivery, runtime enforcement. | Fase 0–6 sebagian besar **terimplementasi** |
| [`52-marketplace/`](52-marketplace/README.md) | Barang fisik antar peer: listing self-signed, pemenuhan & sengketa, verified badge. | **Desain, belum ada kode** |

## Keputusan inti

Vertikal **lisensi** (2026-07-25, masih berlaku penuh):

1. Lisensi DLabsOS core = **lifetime**; plugin/widget = lifetime atau subscription.
2. Device-binding lewat **node pubkey P2P (iroh identity)** yang sudah ada.
3. Revocation & ledger menyebar via **gossip + catch-up P2P**, bukan server pusat.
4. Signing/encryption reuse primitif yang sudah ada; Argon2id khusus KDF key wrapping.
5. Fungsi operasional DMarket dipecah jadi **plugin granular per fungsi**.
6. LicenseChain = **forest hash-chain per-issuer**, content-addressed.
7. Root of trust = **M-of-N multisig dingin**; penjualan harian oleh operational signer.
8. Release package ditandatangani **key terpisah** dari license issuer.
9. Tiap plugin DMarket = **system plugin protected**, tak butuh lisensi.
10. **Pembayaran 100% manual**, di luar sistem. Tak ada payment gateway.

Ekosistem & vertikal **marketplace** (2026-08-06):

11. **Listing self-signed, permissionless** — siapa saja boleh berjualan, tanpa
    cert dari DLabs. DLabs bukan gerbang penjual.
12. **Verified badge berbayar** sebagai fitur premium — cert bermasa-berlaku
    lewat ceremony yang sudah ada; menyatakan identitas diperiksa, **bukan**
    jaminan barang.
13. **Kepercayaan lewat reputasi ber-tanda tangan + web of trust**, skor
    dihitung **lokal**. Tanpa escrow, tanpa arbitrase, tanpa skor global.
14. Marketplace memakai **feed per-penjual + search fan-out**, bukan feed
    katalog global (yang tetap dipakai vertikal lisensi).

Alasan lengkap tiap keputusan: [`60-decision-register.md`](60-decision-register.md).

## Bahasa normatif

- **WAJIB / DILARANG** = invariant keselamatan/integritas — tak boleh dilanggar implementasi.
- **Default v1** = parameter awal yang boleh diubah lewat policy version baru.
- **Gate** = pekerjaan operasional/security yang harus lulus sebelum fase lanjut.
