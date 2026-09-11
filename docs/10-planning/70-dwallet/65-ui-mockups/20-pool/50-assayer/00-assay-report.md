# Mockup — Assay Report

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#mint-pipeline-deposit--authorization).
> Rujukan: [`../../../25-physical-verification.md`](../../../25-physical-verification.md#pipeline-deposit),
> [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#independensi-dan-akses-fisik-auditor).

Layar ini sisi **assayer** di langkah Assay pipeline deposit — paling hulu, sebelum
custodian meng-attest lot. Assayer mengukur massa bruto dan kemurnian dengan
metode terkalibrasi, menandatangani assay report, lalu hash report itu diteruskan
ke `ReserveLotAttestation` custodian
([`../40-custodian/00-lot-attestation.md`](../40-custodian/00-lot-attestation.md)).
Interface **portal off-ledger tanpa wallet** — tidak ada saldo; angka yang
assayer sign menjadi dasar `fine_milligram` yang kelak jadi backing, tapi assayer
sendiri tidak menerima `fine_mg`. Assayer **independen** dari custodian; saat
incident, portal ini juga dipakai untuk **re-assay independen** yang bisa memicu
quarantine.

## Antrean sampel (menunggu assay)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Assayer — Antrean Sampel                  │
├──────────────────────────────────────────────────────────┤
│  Lab: Assayer Independen Nusantara  ·  kalibrasi ✓ 20 Jul  │
│                                                            │
│  Lot / sampel        Asset spec    Gross bruto   Status     │
│  ─────────────────────────────────────────────────────────  │
│  lot_2026-07-25-004  gold-995     1.005.000 mg  ● assay    │
│  lot_2026-07-25-006  gold-995       502.000 mg  ○ antre    │
│  lot_2026-07-10-002  gold-995    (re-assay)     ⚠ incident │
│                                                            │
│  [ Mulai assay → ]                                         │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: baris `incident` (re-assay) ditandai berbeda — konteksnya bukan
deposit baru melainkan verifikasi ulang saat sengketa/migrasi. Status kalibrasi
lab ditampilkan di header karena metode terkalibrasi adalah syarat validitas
report.

## Input & sign assay report

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Assayer — Assay Report                     │
├──────────────────────────────────────────────────────────┤
│  Lot: lot_2026-07-25-004   ·   asset_spec: gold-995        │
│  Minimum fineness spec:  995.000 ppm                       │
│                                                            │
│  Gross mass:      [ 1.005.000 ] mg                         │
│  Fineness:        [ 999.500 ] ppm                          │
│  Fine milligram:    1.004.497 mg   (auto: gross×fineness,   │
│                     rounding AssetSpec)                     │
│                                                            │
│  Metode:                                                   │
│  [x] XRF (non-destruktif, permukaan)                       │
│  [x] Fire assay sampling (destruktif, akurat)              │
│  Sampel disimpan:  ( ) tidak   (•) ya — retensi 90 hari    │
│                                                            │
│  Evidence:  [ 📄 raw XRF + fire assay ]  [ 📷 sampel ]       │
│                                                            │
│  ✍ Sign — Assayer  (assayer_cert_2026_014)                 │
│                              [ Terbitkan Assay Report ]     │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: `fineness < minimum spec` memblokir penerbitan (lihat state di bawah)
— assayer tidak bisa meloloskan logam di bawah standar `AssetSpec`. Dua metode
dicentang bersama karena XRF cepat non-destruktif dilengkapi fire assay yang lebih
akurat; retensi sampel penting untuk memungkinkan re-assay pihak lain kelak.

## Report terbit → hash ke custodian

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Assayer — Report lot_2026-07-25-004       │
├──────────────────────────────────────────────────────────┤
│  ✅ Assay report ditandatangani                            │
│                                                            │
│  assay_report_hash:  sha256:7b1e…9ac4                      │
│  assayer_cert_ref:   assayer_cert_2026_014                 │
│                                                            │
│  Hash ini diteruskan ke ReserveLotAttestation custodian.   │
│  File asli assay report disimpan custodian (bukan assayer)  │
│  sebagai pemegang dokumen kanonis — assayer pegang salinan  │
│  lab + retensi sampel.                                     │
│                                                            │
│  Lanjut: custodian attest lot →                            │
│  ../40-custodian/00-lot-attestation.md                     │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: penegasan "file asli disimpan custodian" penting supaya alur dokumen
jelas — assayer menerbitkan dan sign, tapi pemegang kanonis untuk audit adalah
custodian; assayer menyimpan salinan lab + sampel retensi untuk re-assay.

## Fineness di bawah spec — ditolak

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Assayer — Assay Report                     │
├──────────────────────────────────────────────────────────┤
│  ⛔ Fineness 991.200 ppm < minimum spec gold-995            │
│     (995.000 ppm).                                          │
│                                                            │
│  Logam tidak memenuhi AssetSpec — tidak bisa jadi backing   │
│  di pool ini. Report tetap boleh diterbitkan sebagai        │
│  catatan (fineness apa adanya), tapi lot TIDAK akan         │
│  eligible untuk asset_spec ini.                             │
│                              [ Sign sebagai catatan ] [ Batal ]│
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: assayer tetap boleh mencatat angka jujur apa adanya (report bukan
"lulus/gagal" saja) — yang diblokir adalah lot menjadi eligible di bawah spec.
Ini menjaga assay tetap pengukuran objektif, bukan stempel kelulusan yang bisa
ditekan.

## Re-assay independen saat incident

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Assayer — Re-assay Independen              │
├──────────────────────────────────────────────────────────┤
│  Lot: lot_2026-07-10-002   ·   pemicu: incident custodian  │
│                                                            │
│  Attestation berjalan:  1.308.500 fine mg / 999.200 ppm    │
│  Hasil re-assay ini:    [ 1.307.000 ] fine mg              │
│                         [ 999.100 ] ppm                    │
│                                                            │
│  ⚠ Selisih terdeteksi vs attestation berjalan.             │
│    Attestation lama TIDAK diedit — hasil ini jadi           │
│    version/event baru dan memicu quarantine + incident.     │
│                                                            │
│  ✍ Sign — Assayer (independen dari custodian)               │
│  Rekonsiliasi: ../60-auditor/20-reconciliation.md          │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: re-assay independen adalah mekanisme yang membuat gap "kripto tak
membuktikan kadar" dijembatani manusia — hasilnya tidak menimpa attestation lama,
melainkan jadi event baru yang bisa memicu quarantine. Penegasan "independen dari
custodian" mengikat ke syarat independensi struktural auditor/assayer di dokumen
trust.
