# Mockup — NOC Dashboard (Monitoring Agregat)

> Bagian dari klaster [`../../README.md`](../../README.md). Rujukan:
> [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#monitoring),
> [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#independensi-dan-akses-fisik-auditor).

NOC (Network Operations Console) — satu layar agregat yang menampilkan **9
sinyal monitoring** yang selama ini tersebar di banyak viewer. Tujuannya bukan
menggantikan viewer detail, tapi jadi **halaman pertama** yang dibuka
auditor/monitor tiap pagi: "ada yang butuh perhatian atau semua hijau?" Setiap
sinyal adalah pintu ke drill-down-nya. Prinsip yang dijaga: sistem **menandai**
pola mencurigakan untuk review manusia, tapi **tidak** otomatis menghukum —
mitigasi Sybil, velocity, dan endorsement cluster tetap butuh penilaian orang.

## Overview — 9 sinyal

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Ops — NOC Monitoring (koperasi-bandung)    │
├──────────────────────────────────────────────────────────┤
│  Diperbarui 8 detik lalu · auto-refresh 10s     ● live      │
│                                                            │
│  RESERVE & CHAIN                                            │
│   ✓ Reserve coverage          100,21% · fresh (3 mnt)       │
│   ✓ Chain fork / sequence gap  tidak ada                    │
│                                                            │
│  IDENTITAS & POLA                                           │
│   ✓ Invalid member/binding sig 0 dalam 24 jam               │
│   ⚠ Unusual endorsement cluster 1 pola — perlu review        │
│   ⚠ Unusual mint/exchange veloc 4x rata-rata — perlu review  │
│                                                            │
│  SETTLEMENT & FEE                                           │
│   ✓ Lock melewati SLA          0 lock                       │
│   ✓ Fee mismatch / replay      tidak ada                    │
│                                                            │
│  KUNCI & INFRA                                              │
│   ✓ Key/policy/directory change 2 perubahan (semua sah)      │
│   ✓ Backup / replication lag   12 detik (normal)            │
│                                                            │
│  ⚠ 2 sinyal butuh perhatian.        [ Audit Export → ]      │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: sinyal dikelompokkan (Reserve & Chain, Identitas & Pola, Settlement
& Fee, Kunci & Infra) alih-alih daftar datar 9 baris — mata langsung tahu
"masalahnya di ranah mana". Warna: hijau `✓` normal, kuning `⚠` perlu review,
merah `⛔` sudah jadi incident. Baris yang `⚠`/`⛔` bisa diklik; yang `✓` juga
bisa dibuka tapi tidak menuntut aksi. Header menegaskan data ini **live** (bukan
snapshot basi) — penting supaya auditor percaya "semua hijau" berarti hijau
*sekarang*, bukan sejam lalu.

## Drill-down — unusual endorsement cluster

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Ops — Endorsement Cluster                  │
├──────────────────────────────────────────────────────────┤
│  ⚠ Pola terdeteksi · cluster_2026-07-25-03                  │
│                                                            │
│  5 membership request baru dalam 2 jam, SEMUANYA            │
│  diperkenalkan oleh 2 introducer yang sama:                 │
│                                                            │
│   • introducer  Sari W.  (member sejak 2024)  → 3 request   │
│   • introducer  Budi H.  (member sejak 2025)  → 2 request   │
│                                                            │
│  Request terkait:                                           │
│   ⋯ req_881  ⋯ req_882  ⋯ req_883  ⋯ req_884  ⋯ req_885     │
│                                                            │
│  Ini TIDAK diblokir otomatis — mitigasi Sybil tetap butuh   │
│  review manusia (threat model: "komunitas besar tetap       │
│  perlu review pola endorsement"). Pola ini bisa sah         │
│  (mis. satu keluarga/RT daftar bareng) atau serangan.       │
│                                                            │
│  Keputusan auditor:                                         │
│   [ ✓ Tandai Aman ]   [ ⛔ Buka Incident Flow → ]           │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: drill-down harus menyajikan **cukup konteks untuk memutuskan** —
siapa introducernya, sejak kapan mereka member, request mana saja — bukan cuma
"ada pola aneh". Dua tombol keputusan saling eksklusif dan keduanya **membuat
event baru** (`endorsement_cluster_cleared` atau incident dibuka); tidak ada
opsi "hapus alert diam-diam". "Tandai Aman" mencatat siapa auditor yang
menilai + timestamp, jadi keputusan itu sendiri bisa diaudit belakangan.

## Drill-down — unusual velocity (ringkas)

```text
│  ⚠ Velocity mint/exchange 4x rata-rata 30 hari (2 jam terakhir)│
│    12 mint · 34 exchange · vs baseline ~11/2jam                │
│    Belum dibekukan. Cross-check dengan reserve coverage +      │
│    endorsement cluster sebelum eskalasi.                       │
│    [ ✓ Tandai Aman ]   [ ⛔ Buka Incident Flow → ]            │
```

Reuse banner: [`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md)
§Unusual velocity alert.

## Audit export

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Ops — Audit Export                         │
├──────────────────────────────────────────────────────────┤
│  Rentang:  [ 19 Jul 2026 ]  –  [ 25 Jul 2026 ]             │
│                                                            │
│  Cakupan:                                                   │
│   [x] Ledger (block + checkpoint)                          │
│   [x] Reserve (checkpoint + lot attestation)              │
│   [ ] Fee billing                                          │
│   [x] Monitoring events (alert + keputusan auditor)       │
│   [ ] Physical audit reports                               │
│                                                            │
│  Format:  (•) Signed JSON bundle   ( ) CSV ringkas          │
│                                                            │
│  ⓘ Export mencatat identitas + hash bundle di ledger        │
│    sebagai event (siapa mengunduh apa, kapan).             │
│                                                            │
│                        [ Batal ]   [ Unduh Laporan ]        │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: cakupan multi-select (checkbox), bukan single-select — auditor
sering butuh gabungan ledger+reserve untuk satu review. "Signed JSON bundle"
jadi default karena laporan audit harus bisa diverifikasi ulang belakangan;
CSV cuma untuk pandangan cepat manusia. Fakta bahwa **export itu sendiri
tercatat** disebut eksplisit — konsisten dengan prinsip "temuan = event baru",
akses ke data audit pun jejaknya diaudit.
