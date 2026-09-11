# Settlement Operator — Mockup Console Finalisasi Exchange

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** Layar di folder ini dibayangkan sebagai **console
> operasional online** milik signer settlement DLabs (key hot, machine-bound,
> disertifikasi Root CA cold — bukan Root CA itu sendiri). State lain dirujuk ke
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md).

Folder `10-settlement-operator/` adalah sudut pandang **settlement operator** —
satu-satunya otoritas yang dipercaya **kedua** pool untuk memfinalisasi exchange
lintas-pool. Ini satu dari dua peran DLabs yang **memang** menandatangani sesuatu
(beda dari transaksi intra-pool yang DLabs tidak pernah sign): `SettlementCommit`
butuh otoritas tunggal supaya tidak ada dua commit konflik untuk `settlement_id`
yang sama — issuer pool A tidak berwenang atas pool B, jadi DLabs yang jadi titik
temu. Karena exchange lintas-pool jauh lebih jarang dari transfer harian, ini
tidak menciptakan bottleneck. Layar di sini menonjolkan **verifikasi bukti empat
sisi** (sender sig / source lock / dest approval / allocation) sebelum commit,
sifat **atomic dua sisi** commit-nya, dan **deteksi conflicting commit** yang
otomatis men-suspend settlement key.

## Daftar file (1 layar settlement operator)

| # | File | Isi |
|---|---|---|
| 1 | [`00-settlement-console.md`](00-settlement-console.md) | Daftar contract per state (Quoted / SourceLocked / Approved), verifikasi bukti, terbitkan/tolak `SettlementCommit` atomic, penanganan conflicting commit → key suspended. |

## Prinsip yang dipegang layar di sini

- **DLabs sign di sini, bukan di transaksi intra-pool.** Peran ini eksklusif untuk
  exchange lintas-pool; transfer/mint/redemption harian tetap tanpa tanda tangan
  DLabs.
- **Operational service, bukan Root CA dingin.** Key settlement online
  disertifikasi Root CA cold — mati/rotasinya bukan insiden Root CA.
- **Atomic dua sisi.** `SettlementCommit` menghabiskan source lock, memunculkan
  destination credit, dan memindahkan allocation dalam satu aksi — bukan dua
  langkah terpisah yang bisa gagal separuh.
- **Conflicting commit = incident keras.** Dua commit berbeda untuk satu
  `settlement_id` men-suspend settlement key otomatis.
