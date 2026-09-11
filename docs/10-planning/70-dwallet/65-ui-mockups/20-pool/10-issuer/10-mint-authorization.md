# Mockup — Mint Authorization (Sisi Issuer)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#mint-pipeline-deposit--authorization).
> Rujukan: [`../../../25-physical-verification.md`](../../../25-physical-verification.md#mint-authorization).

Ini **console operator/issuer** — mint **bukan** aksi holder. Holder cuma
melihat entri "mint diterima" di dashboard setelah block commit
([`../../10-member/00-holder/20-dashboard.md`](../../10-member/00-holder/20-dashboard.md)).
Console ini adalah **gerbang terakhir** pipeline deposit: dua langkah hulu
(attestation lot, alokasi reserve) sudah ditandatangani role lain, di sini
issuer menutup gerbang dual-signature dan menerbitkan credit `fine_mg`.

Prinsip yang gate ini tegakkan: mint **hanya** dari `ReserveAllocation` yang
belum terpakai, **tidak bisa** commit dengan satu signature, dan **dibekukan
otomatis** kalau coverage < 100% atau checkpoint stale.

## Pipeline deposit (stepper) — konteks hulu

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Pipeline Deposit               │
├──────────────────────────────────────────────────────────┤
│  Receive ✓ → Authenticate ✓ → Assay ✓ → Quarantine ✓ →     │
│  Lot ✓ → Allocate ✓ → Mint ●                               │
│                                                            │
│  Lot ID:      lot_2026-07-25-004                           │
│  Custodian:   Brankas Utama Bandung                        │
│  Assayer:     PT Uji Logam Nusantara                       │
│                                                            │
│  Lot attestation & assay: role custodian/assayer (tidak    │
│  diduplikasi di sini) →                                     │
│    [ Lot ](../40-custodian/00-lot-attestation.md)          │
│  Allocation detail: role allocation authority →            │
│    [ Alloc ](../20-allocation-authority/00-reserve-allocation.md) │
╰──────────────────────────────────────────────────────────╯
```

Detail penuh tiap langkah hulu ada di role masing-masing —
[`../40-custodian/00-lot-attestation.md`](../../20-pool/40-custodian/00-lot-attestation.md)
dan
[`../20-allocation-authority/00-reserve-allocation.md`](../../20-pool/20-allocation-authority/00-reserve-allocation.md).
Console issuer menampilkannya sebagai ringkasan read-only + link, bukan form
yang bisa diedit di sini.

## `MintAuthorization` — gerbang dual-signature

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Mint Authorization             │
├──────────────────────────────────────────────────────────┤
│  Source allocation:  alloc_2026-07-25-004  (belum terpakai)│
│  Exact metal credit: 1.004.497 fine_mg                     │
│  Issuer target:      koperasi-bandung.id                   │
│  Policy hash:        policy_v3_2026                        │
│                                                            │
│  ┌─ Coverage check ─────────────────────────────────────┐ │
│  │ ✓ Reserve coverage pool     100,2%                    │ │
│  │ ✓ Checkpoint umur           3 menit (fresh)           │ │
│  │ ✓ Allocation belum di-mint  (registry global)         │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Mint TIDAK bisa commit dengan satu signature:            │
│    [ ✍ Sign — Allocation Authority ]  ✓ ditandatangani     │
│    [ ✍ Sign — Issuer ]                ⋯ menunggu           │
│                                                            │
│                          [ Terbitkan Mint ]  (nonaktif 1/2)│
╰──────────────────────────────────────────────────────────╯
```

Setelah 2/2 signature masuk dan coverage fresh, tombol aktif:

```text
│    [ ✍ Sign — Allocation Authority ]  ✓                    │
│    [ ✍ Sign — Issuer ]                ✓                    │
│                                                            │
│                          [ Terbitkan Mint ]  ✅ siap        │
```

## Coverage tidak memenuhi — auto-freeze

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Mint Authorization             │
├──────────────────────────────────────────────────────────┤
│  ⛔ Reserve coverage 98,7% (< 100%) — MINT DIBEKUKAN        │
│     otomatis. Gerbang tidak dapat ditandatangani sampai    │
│     coverage kembali ≥ 100%.                               │
│                                                            │
│  Cek exception di reserve monitoring auditor →             │
│    [ Monitoring ](../60-auditor/00-reserve-monitoring.md)  │
│                                                            │
│    [ ✍ Sign — Issuer ]  (disabled)                         │
╰──────────────────────────────────────────────────────────╯
```

### Banner block — checkpoint stale

```text
│  ⚠ ReserveLiabilityCheckpoint stale (48 menit, > 30 mnt).  │
│    Mint dibekukan sampai checkpoint fresh. Minta refresh    │
│    checkpoint sebelum menandatangani.                       │
│                                          [ Sign ] (disabled)│
```

## Setelah commit

```text
│  ✅ MintAuthorization commit — 1.004.497 fine_mg di-credit  │
│    ke holder tujuan. alloc_2026-07-25-004 ditandai TERPAKAI │
│    (tidak bisa di-mint ulang). Block ter-append ke ledger.  │
```

## Catatan UX

- **Dual-signature bukan formalitas**: tombol "Terbitkan Mint" nonaktif secara
  keras sampai 2/2 signature masuk **dan** coverage fresh ≥ 100% — dua kondisi
  independen, keduanya wajib.
- **Coverage < 100% / stale = auto-freeze**, bukan warning yang bisa
  di-override operator. Ini invariant reserve, bukan preferensi UX.
- **Allocation sekali pakai**: registry global menandai `alloc_*` TERPAKAI saat
  commit, mencegah double-mint dari satu reserve yang sama — console harus
  menampilkan status ini eksplisit di gate.
- **Langkah hulu read-only**: attestation & allocation tidak bisa diedit dari
  console issuer; kalau ada yang salah, perbaikannya di role custodian/allocation
  authority, lalu pipeline diulang.
