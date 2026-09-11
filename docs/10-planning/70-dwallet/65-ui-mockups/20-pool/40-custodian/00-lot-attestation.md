# Mockup — Lot Attestation

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#mint-pipeline-deposit--authorization).
> Rujukan: [`../../../25-physical-verification.md`](../../../25-physical-verification.md#reservelotattestation).

Layar ini sisi **custodian** di pipeline deposit. Logam fisik masuk brankas;
custodian mencatat massa, kemurnian, serial, dan bukti (foto + assay report),
lalu menandatangani `ReserveLotAttestation`. Nilai fineness/mass di sini datang
dari assayer ([`../50-assayer/00-assay-report.md`](../50-assayer/00-assay-report.md)),
custodian yang mengikatnya ke custody fisik (serial, lokasi vault). Interface
**portal off-ledger tanpa wallet** — tidak ada saldo, sign attestation tidak
mencetak `fine_mg`. Ledger cuma simpan `assay_report_hash`; **file aslinya pegang
custodian**, dan itu yang dibuktikan lagi saat audit. Sesudah lot `eligible`,
allocation authority ([`../20-allocation-authority/00-reserve-allocation.md`](../20-allocation-authority/00-reserve-allocation.md))
baru bisa mengalokasikannya.

## Pipeline deposit (posisi custodian)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — Deposit Lot                    │
├──────────────────────────────────────────────────────────┤
│  Receive ✓ → Authenticate ✓ → Assay ✓ → Quarantine ● →      │
│  Lot ○ → (Allocate / Mint di role lain)                     │
│                                                            │
│  Lot ID:      lot_2026-07-25-004                           │
│  Vault:       Brankas Utama Bandung  (dual-control)        │
│  custody_status: pending_assay → eligible                  │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: dua langkah terakhir (Allocate, Mint) sengaja diredupkan — itu bukan
kerja custodian. Portal ini berhenti di penerbitan lot `eligible`.

## `ReserveLotAttestation` — form attest

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — Lot Attestation                │
├──────────────────────────────────────────────────────────┤
│  Lot ID:          lot_2026-07-25-004                       │
│  Asset spec:      gold-995  (v3, LBMA Good Delivery)       │
│                                                            │
│  Gross mass:      [ 1.005.000 ] mg                         │
│  Fineness:        [ 999.500 ] ppm   (dari assay report)    │
│  Fine milligram:    1.004.497 mg    (auto: rounding spec)  │
│  Assay method:    XRF + fire assay sampling               │
│                                                            │
│  Serial bar/paket:                                         │
│  ┌────────────────────────────────────────────────────┐   │
│  │ • AU-BDG-2026-0041   (1 kg)                          │   │
│  │ • AU-BDG-2026-0042   (5 g grain, sisa)               │   │
│  └───────────────────────────────────────────────────┘   │
│                                                            │
│  Evidence fisik:                                           │
│  [ 📷 4 foto serial+segel ]   [ 📄 assay report ]           │
│  assay_report_hash:  sha256:7b1e…9ac4   ✓ dihitung          │
│                                                            │
│  Sign: [ ✓ Assayer ]  [ ✍ Custodian ]  [ ⋯ Allocation auth ]│
│                              [ Terbitkan Lot → pending_assay ]│
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: `fine_milligram` **read-only, auto** dari gross×fineness dengan
rounding `AssetSpec` — custodian tidak mengetik angka saldo langsung (mencegah
salah ketik jadi supply). Baris `assay_report_hash` menegaskan yang masuk ledger
cuma hash; foto/report asli tetap di custody. Signature tri-partit
(assayer + custodian + allocation authority) muncul progresif; lot belum
`eligible` sampai ketiganya lengkap.

## Lot eligible — siap dialokasikan

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — Lot lot_2026-07-25-004        │
├──────────────────────────────────────────────────────────┤
│  ✅ custody_status: eligible                                │
│                                                            │
│  Fine milligram:   1.004.497 mg                            │
│  Signatures:  ✓ assayer  ✓ custodian  ✓ allocation auth     │
│  Dokumen fisik:  ✓ tersimpan (foto + assay report)         │
│                                                            │
│  Lot siap dialokasikan ke issuer oleh allocation authority.│
│  Attestation ini TIDAK bisa diedit — koreksi = version baru.│
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: penegasan "tidak bisa diedit, koreksi = version baru" konsisten dengan
invarian klaster (attestation lama tak pernah dimutasi diam-diam). Kalau kemudian
audit menemukan selisih, itu event/version baru, bukan tombol edit di layar ini.
