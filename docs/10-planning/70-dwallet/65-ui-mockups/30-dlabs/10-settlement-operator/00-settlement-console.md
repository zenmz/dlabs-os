# Mockup — Settlement Operator Console

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#exchange-lintas-pool).
> Rujukan:
> [`../../../45-cross-pool-exchange.md`](../../../45-cross-pool-exchange.md#state-machine),
> [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#dua-peran-dlabs-verifier-pasif-vs-settlement-operator-aktif).

Beda tegas dari fee: di [`../20-billing/`](../20-billing/README.md) DLabs cuma
**menerima kredit** fee tanpa sign apa pun; di sini DLabs **memang sign** —
memfinalisasi `SettlementCommit` yang menghubungkan dua pool. Sisi holder yang
memulai exchange ada di
[`../../10-member/00-holder/80-exchange.md`](../../10-member/00-holder/80-exchange.md);
console ini adalah sisi operator yang menutupnya. Karena satu commit salah bisa
menciptakan nilai ganda lintas-pool, layar menuntut **empat bukti lolos** sebelum
tombol commit aktif, dan menampilkan persamaan konservasi
(`gross_source_fine_mg = recipient_credit + fee credits`) supaya operator tidak
menandatangani contract yang tidak balance.

## Daftar contract masuk per state

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Settlement Console              │
├──────────────────────────────────────────────────────────┤
│  Settlement operator DLabs (online) · stlop_01              │
│                                                            │
│  ┌─ Quoted (2) — belum ada lock, tak butuh aksi ─────────┐ │
│  │  stl_9921  Bandung → Jogja   500.000 fine mg           │ │
│  │  stl_9922  Bandung → Solo    200.000 fine mg           │ │
│  └────────────────────────────────────────────────────┘  │
│  ┌─ SourceLocked (1) — menunggu sisi destination ─────── ┐ │
│  │  stl_9918  Bandung → Jogja   1.200.000 fine mg         │ │
│  │  ✓ source lock durable          ⋯ menunggu destination  │ │
│  └────────────────────────────────────────────────────┘  │
│  ┌─ Approved — siap commit (1) ──────────────────────── ┐ │
│  │  stl_9910  Bandung → Jogja   300.000 fine mg           │ │
│  │  ✓ destination issuer   ✓ allocation authority          │ │
│  └────────────────────────────────────────────────────┘  │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: state diurutkan sesuai state machine
([`45-cross-pool-exchange.md`](../../../45-cross-pool-exchange.md#state-machine)).
`Quoted`/`SourceLocked` sengaja ditandai "tak butuh aksi / menunggu" — operator
cuma boleh commit yang sudah `Approved` (empat bukti lengkap). Ini mencegah
commit prematur sebelum source lock durable dan destination approval terkumpul.

## Terbitkan `SettlementCommit`

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Settlement stl_9910            │
├──────────────────────────────────────────────────────────┤
│  Bandung → Jogja · 300.000 fine mg · deadline 30 mnt tersisa │
│                                                            │
│  Verifikasi bukti (4/4):                                    │
│  ✓ Sender signature                                          │
│  ✓ Source lock (source_lock_tx_ref valid, durable)            │
│  ✓ Destination approval (issuer Jogja)                        │
│  ✓ Allocation reallocation authorized (allocation authority)  │
│                                                            │
│  Konservasi fine mass:                                      │
│  gross_source_fine_mg = recipient_credit + fee credits  ✓     │
│    300.000 = 297.400 (recipient) + 2.600 (fee gram-native)    │
│                                                            │
│  🔒 Kamu satu-satunya otoritas yang dipercaya kedua pool —    │
│     commit ini atomic, tidak bisa ditarik separuh.           │
│                                                            │
│                              [ Tolak ]  [ ✍ Terbitkan Commit ]│
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: tombol commit hanya aktif kalau keempat bukti ✓ **dan** persamaan
konservasi balance — kalau salah satu gagal, tampilkan alasan dan nonaktifkan.
Fee di sini gram-native (konsisten default `asset_credit`); tidak ada input spot
price karena fee dihitung deterministik dari `fine_mg`, bukan estimasi fiat.

## Setelah commit — atomic dua sisi

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Settlement stl_9910            │
├──────────────────────────────────────────────────────────┤
│  ✅ SettlementCommit stl_9910 diterbitkan                     │
│                                                            │
│  Dalam satu aksi atomic:                                    │
│  • Source lock (Bandung) consumed                            │
│  • Destination credit (Jogja) muncul                         │
│  • Reserve allocation berpindah                              │
│                                                            │
│  Bukan dua langkah terpisah yang bisa gagal separuh.         │
│  📢 Kedua pool menerima commit; receipt muncul di sisi holder.│
│                                                            │
│                              [ Kembali ke Console ]         │
╰──────────────────────────────────────────────────────────╯
```

## Conflicting commit — security incident

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — ⛔ Incident                     │
├──────────────────────────────────────────────────────────┤
│  ⛔ DUA commit berbeda untuk settlement_id stl_9910 terdeteksi │
│                                                            │
│  Settlement key SUSPENDED otomatis. Tidak ada commit baru    │
│  yang boleh diterbitkan sampai di-resertifikasi Root CA.     │
│                                                            │
│  • commit_a  sequence 4471  ✍ stlop_01                       │
│  • commit_b  sequence 4471  ✍ stlop_01  ← konflik            │
│                                                            │
│  Lihat banner incident bersama:                             │
│  ../../00-shared/20-incident-banner.md                       │
│                              [ Buka Detail Incident → ]     │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: conflicting commit adalah incident keras — key suspend otomatis,
bukan sekadar warning. Pemulihannya lewat resertifikasi settlement operator dari
Root CA cold (lihat [`../00-root-ca/10-cert-lifecycle.md`](../00-root-ca/10-cert-lifecycle.md)
§Kelola signer operasional), bukan tombol "resume" di console ini. Banner
mengikuti pola komponen bersama di
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md).
