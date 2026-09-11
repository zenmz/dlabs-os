# Mockup — Audit Fisik Vault

> Bagian dari klaster [`../../README.md`](../../README.md). Rujukan:
> [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#independensi-dan-akses-fisik-auditor),
> [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#custodianassayer-incident).

Inilah kerja yang **tidak bisa digantikan software apa pun**: auditor (atau
perwakilan yang ditunjuk) datang ke vault, membuka brankas, dan menghitung
inventaris dengan tangannya sendiri — bukan membaca laporan custodian. Console
ini adalah alat kerja lapangan + tempat mencatat hasilnya kembali ke ledger.
Empat syarat dari trust architecture harus terasa di UI-nya: **independensi**
(auditor ≠ custodian/assayer), **akses fisik nyata**, **jadwal tak sepenuhnya
bisa ditebak** (terjadwal + sewaktu-waktu), dan **hak member memicu ad-hoc**
(quorum). Hasil yang tidak cocok dengan attestation memicu quarantine/incident,
sama seperti re-assay.

Ini mengurangi probabilitas kolusi, **bukan menghilangkannya** — kolusi
custodian+allocation authority+auditor tetap risiko residu yang diakui jujur.

## Jadwal & pemicu audit

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Audit — Jadwal Audit Fisik (koperasi-bdg)  │
├──────────────────────────────────────────────────────────┤
│  Vault:  Brankas Baru Bandung · custodian PT Logam Amanah   │
│                                                            │
│  TERJADWAL                                                  │
│   ✓ 14 Jun 2026   audit rutin      lulus (cocok)            │
│   ○ 02 Agu 2026   audit rutin      akan datang              │
│                                                            │
│  SEWAKTU-WAKTU (unannounced)                                │
│   ⋯ jendela 26 Jul–09 Agu · tanggal TIDAK ditampilkan       │
│     ke custodian — auditor memilih hari-H sendiri           │
│                                                            │
│  AD-HOC (dipicu member)                                     │
│   ⚠ req_audit_2026-07-25 · quorum 12/10 member tercapai     │
│     Alasan: "coverage sempat menyentuh 99% pekan lalu"      │
│     [ Terima & Jadwalkan Kunjungan → ]                      │
│                                                            │
│  [ Mulai Audit Sewaktu-waktu Sekarang → ]                   │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: tanggal audit sewaktu-waktu **sengaja tidak ditampilkan sebagai
tanggal pasti** — hanya jendela — supaya sifat "tak bisa dipersiapkan
custodian" tercermin di UI, bukan cuma di kebijakan. Pemicu member ditampilkan
dengan **quorum meter** (12/10) dan alasannya, karena hak ini milik member
kolektif, bukan inisiatif auditor sendiri; begitu quorum tercapai auditor
**wajib** menjadwalkan (tombol "Terima", bukan "Setujui/Tolak").

## Hitung inventaris — lembar kerja lapangan

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Audit — Hitung Inventaris (unannounced)    │
├──────────────────────────────────────────────────────────┤
│  Audit: audit_2026-07-31-uann · auditor: Rina P. (indep.)   │
│  Waktu mulai: 31 Jul 2026 10:14 · lokasi: vault (on-site)   │
│                                                            │
│  Lot dalam segregated pool (per ReserveLotAttestation):     │
│  ┌──────────────────┬───────────────┬──────────────────┐  │
│  │ Lot              │ Attest ledger │ Hitung fisik saya │  │
│  ├──────────────────┼───────────────┼──────────────────┤  │
│  │ lot_2026-07-10-02│ 1.310.000 mg  │ [ 1.310.000     ] │  │
│  │ lot_2026-06-02-14│   840.000 mg  │ [   840.000     ] │  │
│  │ lot_2026-05-18-07│ 2.150.000 mg  │ [ 2.150.000     ] │  │
│  └──────────────────┴───────────────┴──────────────────┘  │
│                                                            │
│  Total attest ledger:  4.300.000 fine mg                    │
│  Total hitung fisik:   4.300.000 fine mg   ✓ cocok          │
│                                                            │
│  Bukti fisik: [ 📎 foto brankas ]  [ 📎 timbangan ]         │
│                                                            │
│  [ Simpan Draft ]   [ 🔒 Terbitkan Hasil Audit → ]          │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: kolom **"Hitung fisik saya"** adalah input yang diisi auditor di
lokasi — kolom ledger di sebelahnya hanya rujukan, bukan yang auto-mengisi
(kalau ledger mengisi otomatis, gunanya audit independen hilang). Hash foto/berat
dilampirkan sebagai bukti off-protocol; file aslinya tanggung jawab kontraktual
auditor/custodian (ledger cuma simpan hash). Identitas auditor + "indep." +
on-site ditegaskan di header karena independensi & akses fisik adalah inti
kepercayaan hasil ini.

## Hasil tidak cocok — quarantine & incident

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Audit — Hasil Audit (TIDAK COCOK)          │
├──────────────────────────────────────────────────────────┤
│  ⛔ Hitung fisik ≠ attestation ledger                       │
│                                                            │
│   lot_2026-07-10-002                                        │
│     Attest ledger:  1.310.000 fine mg                       │
│     Hitung fisik:   1.305.000 fine mg                       │
│     Selisih:           −5.000 fine mg  ⛔                    │
│                                                            │
│  Tindakan otomatis saat hasil diterbitkan:                  │
│   • lot di-QUARANTINE (keluar dari eligible reserve)        │
│   • coverage pool turun → cek auto-suspend mint/exchange    │
│   • dibuat audit finding event baru (immutable)             │
│   • attestation custodian TIDAK diedit — temuan = versi baru│
│   • incident custodian/assayer dibuka                       │
│                                                            │
│  ⓘ Sama seperti re-assay independen: temuan audit fisik      │
│    yang tak cocok memicu quarantine/incident.               │
│                                                            │
│  [ Batal ]     [ ⛔ Terbitkan Temuan & Buka Incident → ]     │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: seperti di rekonsiliasi, **tidak ada jalan untuk "membetulkan"
angka ledger dari sini** — auditor cuma bisa menerbitkan apa yang ia hitung,
dan sistem yang menarik konsekuensinya (quarantine → coverage turun →
auto-suspend). Semua konsekuensi dieja sebelum tombol ditekan. Banner quarantine
yang muncul ke holder & role lain: [`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md)
§Custodian/assayer incident. Incident custodian:
[`../40-custodian/20-inventory-audit-response.md`](../40-custodian/20-inventory-audit-response.md).
