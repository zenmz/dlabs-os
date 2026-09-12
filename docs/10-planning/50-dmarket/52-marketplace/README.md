# Vertikal Marketplace — Jual-Beli Barang Antar Peer — Index

> Sub-klaster dari [`../README.md`](../README.md). Konsep & batas tanggung jawab
> ada di [`../02-ecosystem-concept.md`](../02-ecosystem-concept.md) — baca itu
> dulu.
>
> **Status (2026-08-07): M0–M4 SELESAI.** Order dipisah dari penerbitan lisensi
> (`App\Commerce\Order\*`), listing + feed per-penjual berjalan
> (`App\Plugins\DMarketGoods\Listing\*`), pencarian fan-out menemukan penjual yang belum
> diikuti (`App\Plugins\DMarketGoods\Search\*`), pemenuhan pesanan + penanganan PII berjalan
> sampai serah-terima (`App\Plugins\DMarketGoods\Order\*`), dan kesaksian transaksi +
> skor lokal sudah hidup (`App\Plugins\DMarketGoods\Reputation\*`) — semuanya terbukti antar
> daemon nyata. **UI-nya sudah ada** (2026-08-07): bagian "Barang (P2P)" di dalam
> plugin `DMarket` — jual, cari, pesan, alamat, bayar, kirim, terima, sengketa,
> kesaksian & skor. Sisa: verified badge (M5) — lihat
> [`../70-next-steps.md`](../70-next-steps.md).
>
> Koreksi penting yang lahir dari M1: identitas penjual adalah **merchant key**,
> bukan tanda tangan endpoint P2P (yang tak mungkin dibuat). Detail:
> [`00-listing-and-seller.md`](00-listing-and-seller.md) §1.

## Bedanya dengan vertikal lisensi

Vertikal ini memakai kernel commerce yang sama (identitas, katalog/discovery,
order, reputasi, key) tapi berbeda di tiga titik yang menentukan:

| | Lisensi | Marketplace |
|---|---|---|
| Otoritas listing | Cert berantai ke root DLabs | **Self-signed** identitas penjual |
| Distribusi katalog | Satu feed global | **Feed per-penjual** + search fan-out |
| Ujung transaksi | Entitlement kriptografis | Bukti serah-terima + reputasi |

Yang **tidak** berbeda: privasi (PII & pembayaran tak pernah masuk broadcast),
append-only (tak ada delete, hanya objek signed baru), dan fail-closed pada
objek yang tak bisa diverifikasi.

## Urutan baca

| # | File | Ringkasan |
|---|---|---|
| 1 | [`00-listing-and-seller.md`](00-listing-and-seller.md) | Objek `Listing` self-signed, identitas penjual, feed per-penjual, kendali spam di sisi penerima. |
| 2 | [`10-fulfillment-and-disputes.md`](10-fulfillment-and-disputes.md) | State machine barang fisik, alamat/PII, resi, serah-terima, sengketa. |
| 3 | [`20-verified-badge.md`](20-verified-badge.md) | Badge penjual berbayar: cert bermasa-berlaku, apa artinya dan apa yang bukan. |

Kepercayaan & skor reputasi dibahas di kernel, bukan di sini:
[`../38-reputation-and-trust-graph.md`](../38-reputation-and-trust-graph.md).
