# Mockup — Reserve Allocation

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#mint-pipeline-deposit--authorization).
> Rujukan: [`../../../25-physical-verification.md`](../../../25-physical-verification.md#reserveallocation).

Layar ini sisi **allocation authority** dalam pipeline deposit. Sebelum sini,
lot sudah di-attest custodian ([`../40-custodian/00-lot-attestation.md`](../40-custodian/00-lot-attestation.md))
dan di-assay ([`../50-assayer/00-assay-report.md`](../50-assayer/00-assay-report.md))
sampai `custody_status = eligible`. Sesudah sini, issuer baru boleh mint sampai
batas remainder alokasi ([`../10-issuer/10-mint-authorization.md`](../10-issuer/10-mint-authorization.md)).
Interface-nya **console operator** — allocation authority menahan satu signature
`ReserveAllocation` dan ikut menandatangani `MintAuthorization`, jadi role ini
bukan portal off-ledger pasif melainkan gerbang aktif. Prinsip yang dijaga:
**registry alokasi global per custody network** — satu lot tak bisa jadi backing
dua issuer, dan mint tak pernah melebihi remainder yang sudah ditandatangani di
sini.

## Registry lot global (daftar kerja)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Registry Alokasi Global         │
├──────────────────────────────────────────────────────────┤
│  Custody network: DLabs Metal Custody (asset_spec: gold-995) │
│  Filter: [ eligible ▾ ]  [ belum dialokasikan ▾ ]           │
│                                                            │
│  Lot                    Status      Fine mg      Alokasi     │
│  ─────────────────────────────────────────────────────────  │
│  lot_2026-07-25-004  ● eligible   1.004.497   ○ belum       │
│  lot_2026-07-24-011  ✓ eligible   2.500.000   ✓ koperasi-bdg │
│  lot_2026-07-24-009  ✓ eligible     780.000   ✓ koperasi-bdg │
│  lot_2026-07-23-002  ⚠ quarantined   —        ⛔ dikunci      │
│                                                            │
│  [ Alokasikan lot terpilih → ]                              │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: kolom "Alokasi" adalah satu-satunya sumber kebenaran soal double-mint
— lot yang sudah menunjuk satu issuer tidak pernah muncul sebagai "belum" untuk
issuer lain. Lot `quarantined` dikunci total, tak bisa dialokasikan sampai
insiden custodian selesai (lihat banner
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md)).

## `ReserveAllocation` — form alokasi

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Reserve Allocation              │
├──────────────────────────────────────────────────────────┤
│  Allocation ID: alloc_2026-07-25-004  (registry global —    │
│  satu reserve tidak dapat dialokasikan ke 2 issuer)         │
│                                                            │
│  Lot:            lot_2026-07-25-004                         │
│  Asset spec:     gold-995  (v3, LBMA Good Delivery)         │
│  Custodian:      Brankas Utama Bandung                      │
│  Eligible lot:   1.004.497 fine mg                          │
│                                                            │
│  Issuer tujuan:  [ koperasi-bandung.id ▾ ]                  │
│  Allocated:      [ 1.004.497 ] fine mg  (≤ eligible lot)    │
│                                                            │
│  ┌─ Issued liability issuer SEBELUM mint ───────────────┐  │
│  │  issued_liability_fine_mg:   8.230.000 fine mg        │  │
│  │  active_lock_fine_mg:          120.000 fine mg        │  │
│  │  Remainder alokasi ini:      1.004.497 fine mg        │  │
│  └───────────────────────────────────────────────────┘   │
│                                                            │
│  Sign: [ ✍ Allocation authority ]  [ ⋯ Custodian ]          │
│                                    [ Terbitkan Allocation ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: panel "issued liability sebelum mint" wajib tampil **sebelum** sign,
supaya allocation authority sadar total tanggungan issuer yang akan naik — bukan
angka yang disembunyikan sampai mint jadi. `allocated` di-clamp keras ≤ eligible
lot; tidak bisa mengetik lebih besar. `ReserveAllocation` di sinilah rumahnya —
gate `MintAuthorization` issuer (lihat [`../10-issuer/10-mint-authorization.md`](../10-issuer/10-mint-authorization.md))
merujuk `allocation_id` yang dihasilkan di sini, bukan cuma `lot_id`.

## Guard double-mint — lot sudah dialokasikan

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Reserve Allocation              │
├──────────────────────────────────────────────────────────┤
│  ⛔ lot_2026-07-24-011 sudah dialokasikan penuh ke           │
│     koperasi-bandung.id (alloc_2026-07-24-011).             │
│     Satu reserve tidak dapat dialokasikan ulang ke issuer   │
│     lain — ini yang mencegah double-mint.                   │
│                                                            │
│     Butuh realokasi? Itu keputusan governance eksplisit,    │
│     bukan lewat form ini. Lihat                             │
│     ../00-governance-root/00-proposal-create.md.            │
│                                    [ Sign ] (disabled)      │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: guard-nya keras (disabled + alasan), bukan warning yang bisa
di-bypass. Realokasi diarahkan ke jalur governance, bukan diam-diam di console
ini.

## Ikut menahan signature `MintAuthorization`

Setelah alokasi terbit, issuer menyusun `MintAuthorization`, tapi mint **tidak
bisa commit** tanpa signature allocation authority juga (dual-signature). Layar
tanda tangan mint ada di sisi issuer
([`../10-issuer/10-mint-authorization.md`](../10-issuer/10-mint-authorization.md));
allocation authority melihat request itu masuk sebagai antrean sign:

```text
│  Antrean tanda tangan mint (butuh allocation authority):    │
│  ┌────────────────────────────────────────────────────┐   │
│  │ mint_req_2026-07-25-004                              │   │
│  │ Issuer: koperasi-bandung.id                          │   │
│  │ Metal credit di-mint:  1.004.497 fine mg             │   │
│  │ Remainder alokasi:     1.004.497 fine mg  ✓ cocok    │   │
│  │ Coverage pool: 100,2%  ✓ fresh (3 menit lalu)        │   │
│  │                          [ ✍ Sign — Allocation ]      │   │
│  └────────────────────────────────────────────────────┘   │
```

Catatan UX: baris "metal credit di-mint vs remainder alokasi" harus **cocok
persis** sebelum tombol sign aktif — allocation authority adalah cek terakhir
bahwa mint tak melebihi apa yang sudah dialokasikan. Kalau coverage < 100% atau
checkpoint stale, mint dibekukan otomatis dan sign disabled (banner sama seperti
sisi issuer).
