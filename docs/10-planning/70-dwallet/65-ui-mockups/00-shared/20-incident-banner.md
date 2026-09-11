# Komponen Bersama — Banner Incident & Suspension

> Bagian dari klaster [`../README.md`](../README.md). Rujukan:
> [`../../15-threat-model.md`](../../15-threat-model.md),
> [`../../55-governance-recovery-operations.md`](../../55-governance-recovery-operations.md)
> §Issuer fork/key compromise, §Custodian incident, §Monitoring.

Ini **komponen banner**, bukan halaman berdiri sendiri — dipakai berulang di
layar lintas-role. Tiap banner di bawah menyebut layar mana yang memakainya,
supaya desainnya konsisten dan tidak dibuat ulang tiap kali dibutuhkan.

## Fork issuer terdeteksi

Dipakai di: holder [`20-dashboard`](../10-member/00-holder/20-dashboard.md),
[`60-transfer-compose`](../10-member/00-holder/60-transfer-compose.md),
[`75-transaction-receipt`](../10-member/00-holder/75-transaction-receipt.md);
governance [`30-fork-resolution`](../20-pool/00-governance-root/30-fork-resolution.md).

```text
│  ⛔ Issuer koperasi-bandung.id SUSPENDED — fork terdeteksi        │
│    Transaksi baru dihentikan. Last uncontested checkpoint:        │
│    chk_2026-07-24-1800. Recovery epoch sedang diproses.            │
```

## Custodian/assayer incident

Dipakai di: holder [`20-dashboard`](../10-member/00-holder/20-dashboard.md);
auditor [`00-reserve-monitoring`](../20-pool/60-auditor/00-reserve-monitoring.md);
custodian [`10-custody-transfer`](../20-pool/40-custodian/10-custody-transfer.md).

```text
│  ⚠ Lot lot_2026-07-10-002 di-quarantine — insiden custodian        │
│    dikeluarkan dari eligible reserve, coverage pool ikut turun.     │
│    Re-assay independen sedang berjalan.                            │
```

## Directory tampering alert

Dipakai di: holder [`30-directory-browse`](../10-member/00-holder/30-directory-browse.md),
[`00-membership-join`](../10-member/00-holder/00-membership-join.md).

```text
│  ⛔ Directory event tidak konsisten terdeteksi — mapping wallet     │
│    ke member tidak bisa diverifikasi. Hubungi issuer.               │
```

## Unusual velocity alert (operator-facing)

Dipakai di: auditor [`10-noc-dashboard`](../20-pool/60-auditor/10-noc-dashboard.md).

```text
│  ⚠ Velocity mint/exchange tidak wajar 2 jam terakhir (4x rata-rata)│
│    Ditandai untuk review manual, belum otomatis dibekukan.          │
```

## Suspension member/wallet (dari governance/recovery)

Dipakai di: holder [`20-dashboard`](../10-member/00-holder/20-dashboard.md),
[`60-transfer-compose`](../10-member/00-holder/60-transfer-compose.md),
[`30-directory-browse`](../10-member/00-holder/30-directory-browse.md);
governance [`40-member-suspension`](../20-pool/00-governance-root/40-member-suspension.md).

```text
│  ⚠ Wallet ini suspended — pengiriman/penerimaan dinonaktifkan.      │
│    Histori tetap terlihat.                                        │
```
