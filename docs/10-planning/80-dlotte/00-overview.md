# DLotte — Overview dan Scope

> Bagian dari klaster [`README.md`](README.md).

## DLotte itu apa

DLotte adalah plugin arisan digital: sekelompok member DWallet menyetor
`fine_mg` secara berkala ke satu wallet collector, lalu satu anggota
menerima pot penuh tiap putaran sampai seluruh anggota kebagian giliran.
Yang dibawa DLotte hanyalah tiga hal:

1. **Kelola grup & keanggotaan** — siapa saja anggotanya, nominal per
   periode, asset spec, dan mode kesepakatan (lihat
   [`10-group-and-mode.md`](10-group-and-mode.md)).
2. **Lacak status putaran** — siapa sudah/belum setor, siapa pemenang
   putaran ini (lihat [`20-round-lifecycle.md`](20-round-lifecycle.md)).
3. **Eksekusi transfer** — setoran ke collector, dan rilis pot ke pemenang
   (lihat [`30-deposit-and-custody.md`](30-deposit-and-custody.md) dan
   [`40-payout-and-partner-redemption.md`](40-payout-and-partner-redemption.md)).

Seluruh perpindahan gram logam adalah transfer intra-pool DWallet standar.
DLotte tidak pernah menyentuh reserve, mint, atau mekanisme ledger inti.

## Yang DLotte bukan

- Bukan platform lending/kredit/yield — tidak ada bunga, tidak ada skoring,
  tidak ada jaminan kolateral.
- Bukan penentu urutan giliran — undian, lelang, atau kesepakatan lain
  terjadi di luar aplikasi; DLotte hanya mencatat hasilnya.
- Bukan ledger atau asset baru — seluruh saldo tetap `fine_mg` di wallet
  DWallet biasa, DLotte tidak punya representasi saldo sendiri.
- Bukan mekanisme escrow kriptografis — "reserve/kunci" setoran adalah
  status pencatatan aplikasi, bukan penguncian spend-authority.
- Bukan flow redemption baru — pencairan fisik/fiat sepenuhnya memakai
  redemption DWallet yang sudah ada.
- Bukan penjamin risiko — kegagalan bayar anggota atau kaburnya collector
  tidak dimitigasi teknis di v1 (lihat
  [`50-open-questions.md`](50-open-questions.md#risiko-residu)).

## Scope v1

**Masuk:**

- pembuatan grup arisan dari subset member satu pool DWallet;
- pengaturan nominal, interval, asset spec, dan mode label per grup;
- pelacakan status setoran per anggota per putaran;
- pencatatan pemenang putaran (input manual, disetujui komunitas);
- eksekusi transfer intra-pool untuk setoran (member → collector) dan rilis
  (collector → pemenang);
- pointer/handoff ke redemption DWallet untuk pencairan fisik/fiat.

**Keluar:**

- algoritma undian atau lelang otomatis;
- penalti/denda keterlambatan setoran;
- escrow multisig atau penguncian kriptografis setoran;
- grup arisan lintas pool DWallet berbeda;
- redemption/custodian flow baru di luar yang sudah didefinisikan DWallet;
- fitur lending, yield, atau leverage dalam bentuk apa pun.

## Peta komponen

```mermaid
flowchart LR
    Member[Member Pool DWallet]
    Group[LotteGroup]
    Round[LotteRound]
    Collector[Wallet Collector]
    Winner[Wallet Pemenang]
    Redemption[Redemption DWallet]
    Partner[Community Partner / Toko Emas]

    Member -->|join| Group
    Group -->|buka putaran| Round
    Member -->|transfer intra-pool: setoran| Collector
    Round -->|catat status paid/unpaid| Collector
    Round -->|pemenang disetujui| Winner
    Collector -->|transfer intra-pool: rilis pot| Winner
    Winner -.->|opsional| Redemption
    Redemption -.->|redeem fisik/fiat| Partner
```

Garis penuh adalah transfer intra-pool DWallet aktual yang dieksekusi
DLotte; garis putus-putus adalah alur opsional yang sepenuhnya milik
DWallet (DLotte cuma menyediakan pointer ke sana).

## Struktur plugin (nanti)

Implementasi teknis DLotte mengikuti kontrak plugin workspace yang sudah
ada — struktur folder, `manifest.json`, dan kontrak `mount`/`unmount`
dijelaskan di
[`docs/00-reference/50-workspace/10-plugins.md`](../../00-reference/50-workspace/10-plugins.md).
Dokumen ini tidak mengenumerasi ulang detail tersebut.
