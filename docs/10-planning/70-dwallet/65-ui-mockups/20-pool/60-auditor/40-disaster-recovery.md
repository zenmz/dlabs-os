# Mockup — Disaster Recovery

> Bagian dari klaster [`../../README.md`](../../README.md). Rujukan:
> [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#disaster-recovery),
> [`../../../25-physical-verification.md`](../../../25-physical-verification.md#model-kepemilikan-fisik).

Ketahanan data audit — kerja yang jarang dipakai tapi kritikal saat dibutuhkan.
Auditor/monitor memantau apakah salinan yang menjadi dasar korroborasi fork
(lihat [`20-reconciliation.md`](20-reconciliation.md)) memang aman: backup
seluruh objek ledger sehat, tersebar di beberapa failure domain, dan **terbukti
bisa dipulihkan** lewat restore drill berkala. Backup yang tidak pernah diuji
restore = backup yang tidak ada. Prinsip yang membedakan console ini dari
sekadar "status hijau": drill yang **gagal** ditampilkan sejujur yang lulus.

Catatan lingkup: backup **dokumen bukti fisik** (foto, assay report) adalah
tanggung jawab kontraktual custodian/assayer, off-protocol — ledger cuma simpan
hash. Console ini memantau backup *ledger*, bukan file fisik itu.

## Status backup & DR — sehat

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Ops — Disaster Recovery (koperasi-bandung) │
├──────────────────────────────────────────────────────────┤
│  BACKUP HEALTH                                              │
│   ✓ Block / checkpoint       terakhir 5 menit lalu          │
│   ✓ TrustDirectory           terakhir 5 menit lalu          │
│   ✓ Settlement / allocation  terakhir 12 menit lalu         │
│   ✓ Certificate graph        terakhir 1 jam lalu            │
│                                                            │
│  FAILURE DOMAIN (target: 3 independen)                      │
│   ✓ Domain A  (on-prem Bandung)     sync 8 dtk lalu         │
│   ✓ Domain B  (cloud region-1)      sync 14 dtk lalu        │
│   ✓ Domain C  (cold offsite)        sync 3 jam lalu         │
│                                                            │
│  TARGET PEMULIHAN                                           │
│   RPO target: 15 menit   ·   RTO target: 4 jam              │
│   RPO aktual (worst): 14 mnt ✓   RTO estimasi: 2j 40m ✓     │
│                                                            │
│  RESTORE DRILL                                              │
│   ✓ Terakhir: 14 Jul 2026  — LULUS                          │
│   ○ Berikutnya: 14 Agu 2026                                 │
│                                                            │
│  [ Riwayat Drill → ]   [ Jalankan Restore Drill Sekarang ]  │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: RPO/RTO ditampilkan **target vs aktual berdampingan** — angka target
sendirian tidak berarti, yang penting apakah aktual masih di dalam target.
Ketiga failure domain diberi label lokasi/tipe (on-prem, cloud, cold offsite)
supaya jelas bahwa "3 domain" itu benar-benar independen, bukan tiga salinan di
rak yang sama.

## Restore drill berjalan

```text
│  ⋯ Restore drill berjalan · dari Domain C (cold offsite)     │
│    Restore block/checkpoint  ✓ selesai (1.203.114 block)     │
│    Restore TrustDirectory    ✓ selesai                       │
│    Restore settlement/alloc  ⋯ berjalan (78%)                │
│    Verifikasi root hash      ○ menunggu                      │
│    Estimasi selesai: ~9 menit                                │
```

## Restore drill GAGAL — perlu tindak lanjut

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Ops — Restore Drill (GAGAL)                │
├──────────────────────────────────────────────────────────┤
│  ✕ Restore drill GAGAL · 25 Jul 2026 09:40                  │
│                                                            │
│  Sebab: cold copy TrustDirectory di Domain C basi 2 hari.   │
│         RPO aktual 2 hari — MELANGGAR target 15 menit.      │
│                                                            │
│  Objek terdampak:                                           │
│   ✕ TrustDirectory (Domain C)   basi 2 hari                 │
│   ✓ Block/checkpoint            OK                          │
│   ✓ Settlement/allocation       OK                          │
│                                                            │
│  Konsekuensi: bila Domain A & B jatuh bersamaan, directory  │
│  tidak bisa dipulihkan ke RPO. SPOF tersembunyi.            │
│                                                            │
│  Perbaikan WAJIB sebelum drill berikutnya (14 Agu 2026).    │
│  Hasil drill ini tercatat sebagai event (tidak disembunyikan)│
│                                                            │
│  [ Buat Tiket Perbaikan → ]   [ Riwayat Drill → ]           │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: kegagalan drill ditampilkan sama menonjol dengan keberhasilan —
menyembunyikan drill gagal justru membuat DR jadi teater. Sebab kegagalan dieja
dalam istilah **RPO yang dilanggar** (bukan cuma "error"), dan **konsekuensi
nyatanya** ("bila A & B jatuh bersamaan…") dijelaskan supaya auditor paham
kenapa ini mendesak, bukan sekadar checkbox merah. Hasil drill — lulus maupun
gagal — jadi event ledger, konsisten dengan prinsip "temuan = event baru".
