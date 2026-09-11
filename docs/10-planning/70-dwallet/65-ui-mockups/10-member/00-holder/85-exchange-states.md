# Mockup — State Exchange (Expired & Aborted)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#exchange-lintas-pool).
> Rujukan: [`../../../45-cross-pool-exchange.md`](../../../45-cross-pool-exchange.md#expiry-dan-unlock),
> [`../../../45-cross-pool-exchange.md`](../../../45-cross-pool-exchange.md#failure-semantics).

Melengkapi happy path di [`80-exchange.md`](80-exchange.md). Dua cabang
non-terminal-sukses yang digambar di sini:

- **`Expired`** — quote lewat `commit_deadline` sebelum `SettlementCommit`
  terbit. Kalau sumber sudah sempat terkunci, source issuer meng-append
  `exchange_unlock` idempotent untuk melepas kunci.
- **`Aborted`** — dibatalkan/ditolak sebelum commit (timeout, penerima menolak,
  atau pre-commit failure). Kunci sumber dilepas via `exchange_unlock`.

Prinsip yang tidak boleh diregresi (failure semantics): **gagal sebelum commit →
tidak ada perpindahan final, lock dilepas.** Hanya `SettlementCommit` yang
mengubah balance; ketiadaan/kegagalan sebelum itu selalu bisa di-unlock
([`../../../45-cross-pool-exchange.md`](../../../45-cross-pool-exchange.md#failure-semantics)).

## State `Expired` — quote lewat `commit_deadline`

Quote punya `commit_deadline` (mis. 30 menit). Kalau operator belum menerbitkan
commit sampai deadline, quote hangus. Deadline hanya membatasi penerbitan commit
— tidak otomatis mengubah balance.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Exchange #EX-2026-0087                   │
├──────────────────────────────────────────────────────────┤
│  ⏱ Quote kedaluwarsa (Expired)                             │
│                                                            │
│  Status: ✓ Quoted → ✕ commit_deadline lewat               │
│                                                            │
│  ┌────────────────────────────────────────────────────┐  │
│  │  Quote 500.000 fine mg → Koperasi Emas Jogja lewat   │  │
│  │  batas commit (30 menit) sebelum SettlementCommit    │  │
│  │  terbit. Rate & fee bisa berubah — minta quote baru. │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Saldo kamu TIDAK berubah. Tidak ada yang terkunci.        │
│                                                            │
│                    [ Tutup ]   [ Minta Quote Baru → ]      │
╰──────────────────────────────────────────────────────────╯
```

Kalau deadline lewat **setelah** sumber sempat dikunci (`SourceLocked`), wallet
menampilkan pelepasan kunci eksplisit:

```text
│  ⏱ commit_deadline lewat setelah sumber terkunci.          │
│    Source issuer melepas kunci (exchange_unlock).           │
│    503.800 fine mg kembali tersedia di Utama.               │
```

Kalau source issuer sendiri gagal melakukan unlock, recovery operator dapat
unlock berdasarkan expired contract + recovery certificate — dari sisi holder
tampil sebagai "pelepasan kunci sedang diproses", bukan saldo hilang.

## State `Aborted` — dibatalkan/ditolak sebelum commit

`Aborted` bisa dipicu dari `SourceLocked` (timeout/reject) atau `Approved`
(pre-commit failure). Apa pun pemicunya, hasilnya sama: kunci sumber dilepas.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Exchange #EX-2026-0087                   │
├──────────────────────────────────────────────────────────┤
│  ✕ Exchange dibatalkan (Aborted)                           │
│                                                            │
│  Status: ✓ SourceLocked → ✕ Aborted → 🔓 unlock            │
│                                                            │
│  ┌─ Alasan ─────────────────────────────────────────────┐ │
│  │  ⚠ Penerima (Siti Aminah) tidak menyetujui menerima   │ │
│  │    kredit lintas-pool. Exchange dihentikan.           │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  🔓 exchange_unlock diterapkan — 503.800 fine mg kembali   │
│     tersedia sepenuhnya di Utama.                          │
│                                                            │
│                    [ Tutup ]   [ Coba Lagi → ]             │
╰──────────────────────────────────────────────────────────╯
```

Variasi alasan `Aborted` (banner sama, isi berbeda):

```text
│  ⚠ Timeout menunggu approval issuer tujuan.                │
│    Kunci dilepas (exchange_unlock). Saldo kembali penuh.   │
```

```text
│  ⚠ Pre-commit failure (allocation coverage tak cukup di    │
│    sisi tujuan). Settlement dibatalkan sebelum commit.      │
│    Kunci dilepas — tidak ada perpindahan final.            │
```

## Catatan UX

- **Bedakan `Expired` dari `Aborted`.** `Expired` = waktu habis (quote hangus,
  bisa jadi belum ada lock); `Aborted` = keputusan/kegagalan aktif sebelum
  commit. Keduanya sama-sama tidak mengubah balance secara final.
- **`unlock` selalu ditampilkan eksplisit** kalau ada lock yang dilepas, supaya
  holder yakin saldonya kembali — bukan menghilang di limbo.
- **Setelah `Committed` tidak ada jalan mundur ini.** Begitu `SettlementCommit`
  terbit, kedua sisi berubah logis sekaligus; tidak ada `Expired`/`Aborted`
  sesudahnya (lihat [`80-exchange.md`](80-exchange.md) dan
  [`75-transaction-receipt.md`](75-transaction-receipt.md)).
- Sisi operator/allocation authority yang memutuskan approve/abort ada di
  [`../../30-dlabs/10-settlement-operator/00-settlement-console.md`](../../30-dlabs/10-settlement-operator/00-settlement-console.md).
