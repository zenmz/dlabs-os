# Mockup — Exchange Lintas Pool

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#exchange-lintas-pool).
> Rujukan: [`../../../45-cross-pool-exchange.md`](../../../45-cross-pool-exchange.md#alur),
> [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool).

Exchange memindah kepemilikan `fine_mg` dari wallet holder di satu pool ke
penerima di pool lain. Ini bukan transfer intra-pool: butuh kontrak lintas-pool
dan satu `SettlementCommit` global.

Prinsip yang tidak boleh diregresi:

- **v1 hanya same-spec** — `asset_spec_id` kedua pool harus entri registry
  kanonik DLabs yang sama, fine mass basis sama, `custody_network_id` sama.
  Gold↔silver / beda fineness tidak masuk flow ini.
- **Satu `SettlementCommit` global** jadi sumber kebenaran (mengurangi balance
  pool asal, menambah pool tujuan, merealokasi reserve). Mirror per-pool cuma
  index/cache.
- **Beda Root CA → settlement digital tidak berlaku sama sekali.** Satu-satunya
  jalur adalah redeem fisik + mint ulang — mahal dan by design jarang.
- **Fee settlement DLabs default gram-native** (`asset_fee_credits`, role
  `asset_network_fee`), atomic di commit yang sama; rupiah cuma estimasi
  tampilan.

## Same Root CA — happy path (`Quoted → Lock → Approve → Commit`)

Holder memilih pool tujuan; wallet memverifikasi kedua pool disahkan Root CA
DLabs yang sama sebelum menawarkan jalur normal. Penerima dikenali via
`CounterpartyMemberCard` (kedua pool bertukar kartu identitas member).

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Exchange Lintas Pool                     │
├──────────────────────────────────────────────────────────┤
│  Dari:     Utama · Komunitas Bandung                       │
│  Ke pool:  [ Koperasi Emas Jogja               ▾ ]         │
│            ✓ Root CA sama (DLabs) — exchange normal        │
│                                                            │
│  Penerima: 👤 Siti Aminah                                  │
│            dikenal via CounterpartyMemberCard ✓            │
│                                                            │
│  Jumlah:   [ 500.000 ] fine mg   (asset_spec: gold-995)    │
│                                          [ Gram ] [ Rupiah ]│
│                                                            │
│  ┌─ Quote (berlaku 30 menit · commit_deadline) ─────────┐ │
│  │  Rate: 1:1 fine mass (same-spec)                      │ │
│  │  Diterima Siti          500.000 fine mg              │ │
│  │  Fee tujuan (issuer Jogja)    2.000 fine mg          │ │
│  │  Fee settlement DLabs         1.800 fine mg          │ │
│  │      (≈ Rp 3.330 — estimasi tampilan)                │ │
│  │  ──────────────────────────────────────────────     │ │
│  │  Total debit dari Utama     503.800 fine mg          │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Status: ● Quoted → ○ SourceLocked → ○ Approved → ○ Commit │
│                                                            │
│                       [ Batal ]   [ 🔒 Kunci Sumber → ]    │
╰──────────────────────────────────────────────────────────╯
```

### Progres setelah lock (menunggu approval & commit)

Sesudah holder tanda tangan, langkah berikutnya di luar kendali holder: issuer
tujuan menyetujui, allocation authority merealokasi backing, lalu settlement
operator DLabs menerbitkan `SettlementCommit`. Wallet menampilkan progres.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Exchange #EX-2026-0087                   │
├──────────────────────────────────────────────────────────┤
│  Status: ✓ Quoted → ✓ SourceLocked → ● Approved → ⋯ Commit │
│                                                            │
│  ✓ Sumber dikunci (exchange_lock di ledger Bandung)        │
│  ✓ Issuer Jogja menyetujui penerima Siti Aminah           │
│  ⋯ Menunggu settlement operator DLabs menerbitkan commit   │
│                                                            │
│  ⚠ Belum final. Saldo baru berpindah setelah               │
│    SettlementCommit terbit & receipt tervalidasi.          │
│                                                            │
│  Batas commit: 30 menit lagi (commit_deadline)             │
╰──────────────────────────────────────────────────────────╯
```

Setelah `Committed`, detail `SettlementCommit` (bukti) dibuka lewat
[`75-transaction-receipt.md`](75-transaction-receipt.md). Sisi operator yang
memverifikasi dan menerbitkan commit ada di
[`../../30-dlabs/10-settlement-operator/00-settlement-console.md`](../../30-dlabs/10-settlement-operator/00-settlement-console.md).

## Beda Root CA — `SettlementCommit` tidak tersedia

Kalau pool tujuan tidak disahkan Root CA yang sama, UI **wajib** menolak jalur
settlement sejak awal dan menjelaskan satu-satunya jalur yang ada: redeem fisik
+ mint ulang. Jalur ini sengaja mahal (assay + custody penuh dua kali), bukan
alternatif rutin — lihat
[`../../../45-cross-pool-exchange.md`](../../../45-cross-pool-exchange.md#exchange-lintas-root-ca).

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Exchange Lintas Pool                     │
├──────────────────────────────────────────────────────────┤
│  Dari:     Utama · Komunitas Bandung                       │
│  Ke pool:  [ Pool Eksperimen                    ▾ ]        │
│            ⚠ Root CA berbeda — SettlementCommit tak tersedia│
│                                                            │
│  ┌────────────────────────────────────────────────────┐  │
│  │  Exchange langsung TIDAK didukung antar Root CA      │  │
│  │  berbeda. Tidak ada allocation authority/settlement  │  │
│  │  operator bersama yang bisa memverifikasi kedua sisi.│  │
│  │                                                      │  │
│  │  Satu-satunya jalur:                                 │  │
│  │   1. Redeem fisik dari Utama (logam keluar custody)  │  │
│  │   2. Kirim logam fisik ke custodian pool tujuan      │  │
│  │   3. Mint ulang di Pool Eksperimen (assay dari nol)  │  │
│  │                                                      │  │
│  │  Estimasi biaya: assay + custody ulang — jauh lebih  │  │
│  │  mahal dari fee exchange biasa. Jarang & tidak instan.│  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│                    [ Batal ]   [ Mulai Redemption → ]      │
╰──────────────────────────────────────────────────────────╯
```

Tombol "Mulai Redemption" mengalihkan ke [`90-redemption.md`](90-redemption.md)
(langkah 1); langkah mint ulang di sisi tujuan mengikuti pipeline deposit dan
di luar kendali wallet holder.

## Catatan UX

- **Cek Root CA sebelum quote.** Begitu pool tujuan dipilih, wallet menampilkan
  hasil verifikasi Root CA; jalur normal hanya dibuka kalau ✓ sama.
- **`commit_deadline` ≠ masa berlaku commit.** Deadline membatasi *penerbitan*
  commit; commit yang terbit sebelum deadline valid selamanya. State setelah
  deadline lewat (`Expired`) dan pembatalan (`Aborted`) digambar di
  [`85-exchange-states.md`](85-exchange-states.md).
- **Penerima tidak bisa dipaksa** — destination pool policy bisa mensyaratkan
  consent recipient sebelum issuer approve (anti-dust). Kalau penerima menolak,
  exchange masuk `Aborted` dan lock dilepas.
- Fee tujuan (issuer) dan fee settlement DLabs ditampilkan terpisah; keduanya
  default gram-native. Toggle rupiah murni display
  ([`../../00-shared/10-unit-display-toggle.md`](../../00-shared/10-unit-display-toggle.md)).
