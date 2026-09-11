# Mockup — Reserve Monitoring (Proof-of-Reserve)

> Bagian dari klaster [`../../README.md`](../../README.md). Rujukan:
> [`../../../25-physical-verification.md`](../../../25-physical-verification.md#proof-of-reserve-yang-jujur),
> [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#monitoring).

Viewer `ReserveLiabilityCheckpoint` — jendela paling sering dibuka auditor untuk
menjawab satu pertanyaan: **apakah logam yang bisa dipertanggungjawabkan masih
menutupi seluruh saldo yang beredar?** Checkpoint ini ditandatangani bersama
custodian, allocation authority, dan auditor, jadi angka di sini bukan klaim
sepihak issuer. Viewer yang sama dibaca **issuer** (untuk tahu kapan mint aman)
dan **cuplikan coverage %-nya muncul di dashboard holder**
([`../10-issuer/00-account-binding-open.md`](../10-issuer/00-account-binding-open.md),
holder [`../../10-member/00-holder/README.md`](../../10-member/00-holder/README.md)) —
tapi hanya auditor yang membaca layar penuh berikut exceptions mentahnya.

Penting: coverage 100%+ **tidak** berarti logam pasti ada. Ia berarti *angka
pernyataan* konsisten. Bukti keberadaan logam datang dari audit fisik
([`30-physical-audit.md`](30-physical-audit.md)), bukan dari layar ini.

## Happy path — coverage sehat, checkpoint fresh

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Ops — Reserve Monitoring (koperasi-bandung)│
├──────────────────────────────────────────────────────────┤
│  Checkpoint: chk_2026-07-25-0912   ✓ fresh (3 menit lalu)   │
│  Ditandatangani: custodian ✓  allocation ✓  auditor ✓       │
│                                                            │
│  ┌────────────────────────────────────────────────────┐  │
│  │  Eligible reserve       52.480.300 fine mg           │  │
│  │  Total liability        52.371.000 fine mg           │  │
│  │  Active locks               50.000 fine mg           │  │
│  │  ──────────────────────────────────────────────────  │  │
│  │  Coverage ratio               100,21%  ✓             │  │
│  │  Surplus                    109.300 fine mg          │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Cutoff sequence per issuer:  koperasi-bandung → seq_48231  │
│  Exceptions:  ○ tidak ada                                   │
│                                                            │
│  🔒 Kriptografi membuktikan integritas PERNYATAAN, bukan     │
│     keberadaan logam. Verifikasi fisik: audit terjadwal      │
│     berikutnya 02 Agu 2026 → 30-physical-audit.md            │
│                                                            │
│  [ Riwayat Checkpoint → ]   [ Audit Fisik → ]  [ Export → ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: coverage ditampilkan dua desimal (`ppm` dibulatkan ke %) supaya
selisih tipis di sekitar 100% tetap terbaca — 100,21% dan 99,98% harus jelas
beda. Surplus/shortfall ditulis eksplisit dalam `fine_mg`, bukan cuma rasio,
supaya auditor bisa langsung menaksir kelonggaran.

## Coverage < 100% — auto-suspend

Ini bukan tombol yang ditekan auditor; sistem membekukan sendiri begitu
checkpoint bertanda coverage di bawah 100% masuk. Auditor melihat konsekuensinya
dan meng-drill exception-nya.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Ops — Reserve Monitoring (koperasi-bandung)│
├──────────────────────────────────────────────────────────┤
│  ⛔ Coverage 98,74% — DI BAWAH 100%                          │
│     chk_2026-07-25-1420 · fresh (1 menit lalu)              │
│                                                            │
│  Auto-suspend AKTIF:                                        │
│   ⛔ Mint terkait pool ini          DIBEKUKAN               │
│   ⛔ Exchange masuk/keluar pool ini  DIBEKUKAN               │
│   ✓ Transfer intra-pool holder      tetap berjalan          │
│   ✓ Redemption holder               tetap berjalan          │
│                                                            │
│  Kenapa transfer/redemption jalan: keduanya tidak menambah  │
│  liability baru; membekukannya justru menyandera holder     │
│  atas masalah di sisi reserve, bukan di sisi mereka.        │
│                                                            │
│  Exceptions:                                                │
│   ⚠ shortfall_2026-07-24 · lot_2026-07-10-002               │
│     (1.310.000 fine mg di-quarantine, insiden custodian)    │
│                                                            │
│  [ Buka Incident Flow → ]  [ Rekonsiliasi Lot → ]           │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: perbedaan aksi yang beku vs jalan digambar sebagai **daftar per-aksi
dengan ikon**, bukan satu kalimat — auditor (dan holder yang lihat cuplikannya)
harus bisa scan cepat "apa yang masih boleh saya lakukan". Banner quarantine lot
memakai komponen bersama
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md)
(§Custodian/assayer incident) supaya konsisten dengan yang muncul di holder.

## Stale checkpoint — mint ditahan, coverage lama masih terlihat

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Ops — Reserve Monitoring (koperasi-bandung)│
├──────────────────────────────────────────────────────────┤
│  ⚠ Checkpoint STALE — terakhir 41 menit lalu                │
│    (melewati SLA freshness 15 menit)                        │
│                                                            │
│  chk_2026-07-25-0912 · coverage terakhir 100,21% (mungkin   │
│  sudah tidak akurat — angka di bawah dari snapshot lama)     │
│                                                            │
│  ⚠ Mint baru DITAHAN sampai checkpoint segar masuk.         │
│    Transfer/redemption/exchange tetap berjalan atas         │
│    coverage terakhir yang masih ≥100%.                      │
│                                                            │
│  Kemungkinan sebab: allocation authority offline / lag      │
│  replikasi. Cek NOC → sinyal "Backup/replication lag".      │
│                                                            │
│  [ NOC Dashboard → ]                                         │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: saat stale, angka lama tetap ditampilkan tapi **diberi disclaimer
eksplisit** ("mungkin sudah tidak akurat") — menyembunyikannya malah bikin
auditor buta, tapi menyajikannya seolah fresh itu menyesatkan. Bedakan jelas
dua rezim pembekuan: coverage<100% membekukan mint **dan** exchange; stale hanya
**menahan mint** (belum ada bukti coverage jatuh, cuma belum ada bukti segar).
