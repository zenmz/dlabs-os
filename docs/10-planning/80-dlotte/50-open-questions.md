# Open Questions dan Next Steps

> Bagian dari klaster [`README.md`](README.md).

## A. Keputusan yang sudah dikunci

| Gap | Keputusan v1 | Dokumen |
|---|---|---|
| Satuan setoran/pencairan | `fine_mg` via transfer intra-pool DWallet, bukan fiat internal | [`00-overview.md`](00-overview.md) |
| Model custody setoran | Trust-based di wallet collector, bukan escrow/multisig | [`30-deposit-and-custody.md`](30-deposit-and-custody.md) |
| Penentuan pemenang | Input manual admin grup, `mode_label` cuma metadata | [`10-group-and-mode.md#mode-label-bukan-logika`](10-group-and-mode.md#mode-label-bukan-logika) |
| Keanggotaan lintas pool | Tidak didukung v1, satu grup = satu pool DWallet | [`10-group-and-mode.md#keanggotaan`](10-group-and-mode.md#keanggotaan) |
| Redemption pencairan | Reuse penuh flow redemption DWallet, tidak ada flow baru | [`40-payout-and-partner-redemption.md`](40-payout-and-partner-redemption.md) |

## B. Default prototype

| Parameter | Default | Diubah melalui |
|---|---|---|
| Rilis parsial saat ada anggota menunggak | Tidak diizinkan — putaran wajib `ReadyToRelease` (semua `paid`) dulu | Kesepakatan grup di luar app; tidak ada override UI di v1 |
| Jumlah asset spec per grup | Satu (`asset_spec_id` tetap, tidak campur emas/perak) | Buat grup baru dengan asset spec berbeda |
| Wewenang trigger rilis putaran | Admin/creator grup | Revisi desain berikutnya kalau butuh approval multi-anggota |

## C. Gate yang harus lulus

### G1 — Dependency DWallet fungsional

Implementasi `plugins/DLotte` **tidak dimulai** sebelum DWallet
minimal punya:

- wallet creation & activation (lihat
  [`../70-dwallet/12-wallet-creation.md`](../70-dwallet/12-wallet-creation.md));
- transfer intra-pool yang berfungsi end-to-end (lihat
  [`../70-dwallet/35-transaction-protocol.md`](../70-dwallet/35-transaction-protocol.md));
- redemption fisik/fiat yang berfungsi (lihat
  [`../70-dwallet/50-redemption.md`](../70-dwallet/50-redemption.md)).

### G2 — Struktur plugin siap

Implementasi mengikuti kontrak `plugins/{Nama}` +
`plugins/{Nama}/frontend` di
[`docs/00-reference/50-workspace/10-plugins.md`](../../00-reference/50-workspace/10-plugins.md)
sebelum di-pack/install.

## D. Risiko residu

- **Collector dapat kabur/spend dini** — tidak ada perlindungan teknis
  terhadap setoran yang sudah terkumpul di wallet collector sebelum
  dirilis (lihat
  [`30-deposit-and-custody.md#risiko-yang-secara-sadar-tidak-dimitigasi`](30-deposit-and-custody.md#risiko-yang-secara-sadar-tidak-dimitigasi)).
- **Anggota kabur setelah menang giliran awal** — risiko kredit bergilir
  klasik arisan, sepenuhnya di luar mitigasi teknis DLotte, murni trust
  komunitas.
- **Tidak ada verifikasi nominal rilis** — DLotte tidak memvalidasi jumlah
  transfer rilis collector sama dengan `target_amount_fine_mg` di level
  protokol; hanya menampilkan riwayat untuk transparansi.

Ketiga risiko ini adalah batas desain v1 yang disadari, bukan celah yang
lupa ditutup — konsisten dengan keputusan bahwa DLotte tidak ikut campur
urusan kepercayaan antar-anggota (lihat
[`README.md`](README.md#keputusan-inti-v1) poin 9).

## Next steps

1. Tunggu **G1** — pantau progres implementasi DWallet
   (`docs/10-planning/70-dwallet/70-next-steps.md`).
2. Setelah G1 lulus, mulai `plugins/DLotte` +
   `plugins/{Nama}/frontend/dlotte` mengikuti G2.
3. Revisit dokumen ini kalau ada kebutuhan baru dari komunitas (mis.
   approval multi-anggota untuk rilis, atau dukungan rilis parsial) —
   perbarui sebagai revisi desain, bukan menambal diam-diam.
