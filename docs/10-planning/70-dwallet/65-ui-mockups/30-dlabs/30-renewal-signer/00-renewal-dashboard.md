# Mockup — Renewal Dashboard (Operational Signer)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#root-ca-cert-lifecycle-masa-berlaku--auto-renewal).
> Rujukan:
> [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#masa-berlaku-dan-auto-renewal-cert),
> [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#cert-renewal-bukan-fee-incident).

Dashboard ini menjalankan **cek renewal otomatis** yang di
[`../00-root-ca/10-cert-lifecycle.md`](../00-root-ca/10-cert-lifecycle.md)
sengaja **tidak** muncul di layar Root CA cold — memvisualkan pemisahan cold/hot.
Keputusan di sini murni cek angka: dalam **trailing window** menjelang
`not_after` (default 90 hari), apakah kumulatif `asset_network_fee` yang
dikreditkan ke DLabs dari pool itu ≥ **floor cost-recovery**, dan apakah
invariant kesehatan terjaga (coverage 100%, tidak ada incident terbuka). Lolos →
reissue otomatis (network fee yang sudah mengalir itu sendiri jadi
"pembayaran"-nya, tidak ada fee renewal terpisah). Tidak lolos → cert dibiarkan
expired natural. Yang wajib jelas di UI: floor itu **cost-recovery, bukan
profit-gate**, dan cert gagal-renew **bukan fee incident**.

## Peta renewal per pool (trailing window)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Renewal Signer (rensign_02)     │
├──────────────────────────────────────────────────────────┤
│  Trailing window 90 hari · floor = cost-recovery (policy)    │
│                                                            │
│  Pool                fee 90h / floor    invariant   cert     │
│  ┌────────────────────────────────────────────────────┐  │
│  │ Koperasi Bandung   214k / 20k  ✓     ✓ sehat  auto-ok  │  │
│  │ Koperasi Perak Solo 26k / 20k  ✓     ✓ sehat  auto-ok  │  │
│  │ Koperasi Emas Blitar 31k / 20k ✓     ⚠ incident HOLD   │  │
│  │ Paguyuban Emas Kudus 6k / 20k  ✕     ✓ sehat  akan exp. │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ℹ Threshold = floor pemulihan biaya, BUKAN target profit.   │
│    Angka floor dipublikasikan (auditable), bukan tertutup.  │
│                              [ Buka pool → ]               │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: tabel memisahkan **dua gate** — fee vs floor (✓/✕) dan invariant
kesehatan (✓/⚠). Blitar lolos fee tapi punya incident terbuka → `HOLD` (bukan
auto-renew sampai incident tuntas). Kudus di bawah floor → `akan expired`. Floor
ditampilkan sebagai angka konkret supaya siapa pun bisa audit kenapa suatu pool
lolos/tidak — tidak ada keputusan tertutup.

## Pool lolos — auto-reissue log

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Renewal (Koperasi Bandung)     │
├──────────────────────────────────────────────────────────┤
│  Cert lama not_after: 12 Sep 2026 (renewal window aktif)     │
│                                                            │
│  Cek threshold (trailing 90 hari):                          │
│  ✓ Kumulatif asset_network_fee:  214.000 mg ≥ floor 20.000 mg │
│  ✓ Reserve coverage 100%                                     │
│  ✓ Tidak ada suspension / incident terbuka                   │
│                                                            │
│  → REISSUE OTOMATIS                                         │
│  ✅ Cert baru not_after: 12 Sep 2027 (menyambung sebelum exp.)│
│    Tidak ada transaksi fee tambahan — network fee yang sudah  │
│    mengalir itu sendiri jadi "pembayaran" renewal.          │
│                                                            │
│  ℹ Reissue rutin dijalankan signer online ini; ceremony       │
│    Root CA cold tidak perlu dibuka.                          │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: log menegaskan "tidak ada fee tambahan" — konsisten bahwa renewal
tidak punya fee terpisah dari genesis fee one-time. Cert baru menyambung sebelum
`not_after` lama supaya rantai cert tidak pernah putus untuk pool yang lolos.

## Pool tidak lolos — dibiarkan expired (BUKAN incident)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Renewal (Paguyuban Kudus)      │
├──────────────────────────────────────────────────────────┤
│  Cert not_after: 20 Jul 2026 (SUDAH LEWAT)                   │
│                                                            │
│  Cek threshold (trailing 90 hari):                          │
│  ✕ Kumulatif asset_network_fee: 6.400 mg < floor 20.000 mg   │
│  ✓ Reserve coverage 100% · ✓ tidak ada incident              │
│                                                            │
│  → TIDAK auto-reissue · cert dibiarkan expired natural        │
│                                                            │
│  Status pool: expired_isolated                              │
│  • SettlementCommit lintas-pool: TERPUTUS                    │
│  • Operasi internal (transfer/mint/membership): TETAP JALAN  │
│    di bawah governance root pool                             │
│                                                            │
│  ⚠ Ini BUKAN fee incident — cuma aktivitas di bawah floor    │
│    cost-recovery. Tidak ada suspension/investigasi.         │
│  Pool bisa minta reissue MANUAL kapan saja:                 │
│    ../../20-pool/00-governance-root/60-reissue-request.md    │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: layar sengaja membedakan tegas **isolated ≠ dibekukan** — hanya
`SettlementCommit` yang putus; operasi internal pool tetap penuh di bawah
governance root. Banner "BUKAN fee incident" wajib, konsisten dengan
[`55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#cert-renewal-bukan-fee-incident):
gagal-renew tidak masuk kategori suspension/investigasi. Jalur resume adalah
reissue manual lewat governance root pool → approve di Root CA cold
([`../00-root-ca/10-cert-lifecycle.md`](../00-root-ca/10-cert-lifecycle.md)),
bukan tombol di dashboard ini.
