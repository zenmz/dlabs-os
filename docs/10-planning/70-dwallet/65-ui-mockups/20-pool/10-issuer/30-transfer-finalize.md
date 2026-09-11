# Mockup — Transfer Finalize (Sisi Issuer)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#transfer-intra-pool).
> Rujukan: [`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#validasi-issuer).

Ini **console operator/issuer** — sisi validasi & finalisasi dari alur transfer.
Sisi holder (compose, sign intent, lihat state hasil) ada di
[`../../10-member/00-holder/70-transfer-states.md`](../../10-member/00-holder/70-transfer-states.md).
Di console ini issuer menerima `TransactionIntent` yang **sudah ditandatangani
holder** dan memutuskan: `Committed` (append block, lihat
[`20-ledger-sequencer.md`](20-ledger-sequencer.md)) atau `Rejected` (dengan
alasan). Transisi: `Validating` → `Committed`/`Rejected`.

Prinsip: issuer **tidak menciptakan** transfer — ia hanya memvalidasi intent
holder dalam durable serial transaction. Ia tidak bisa menggeser saldo tanpa
signed intent, dan tidak bisa mengubah jumlah (holder sign **exact** intent).

## Validasi intent masuk

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Validasi Transfer (intent_7c21)│
├──────────────────────────────────────────────────────────┤
│  Dari:  Andi Wijaya  →  Ke:  Budi Santoso                  │
│  Jumlah: 1.000.000 fine_mg  (+ fee gram-native)           │
│                                                            │
│  ┌─ Gate validasi (durable serial txn) ─────────────────┐ │
│  │ ✓ sender member + binding aktif, spend key cocok      │ │
│  │ ✓ recipient member/binding aktif                      │ │
│  │ ✓ keduanya resolve dari TrustDirectory checkpoint     │ │
│  │ ✓ holder signature + key version valid                │ │
│  │ ✓ account_seq tepat berikutnya (#312 → #313)          │ │
│  │ ✓ intent_id idempoten (belum di-sequence)             │ │
│  │ ✓ intent belum expired                                │ │
│  │ ✓ fee policy hash cocok; payee & fine_mg cocok        │ │
│  │ ✓ available balance cukup setelah lock                │ │
│  │ ✓ debit = credit                                      │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│                            [ Tolak ]   [ Commit → block ] │
╰──────────────────────────────────────────────────────────╯
```

## Committed — sequence block

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Transfer Committed             │
├──────────────────────────────────────────────────────────┤
│  ✅ intent_7c21 → block #48.212  (append + materialize     │
│     atomic). Signed receipt dikirim ke holder.             │
│                                                            │
│  Sisi holder melihat "Committed" + inclusion proof:        │
│    [ Receipt ](../../10-member/00-holder/75-transaction-receipt.md) │
╰──────────────────────────────────────────────────────────╯
```

## Rejected — dengan alasan eksplisit

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Transfer Rejected             │
├──────────────────────────────────────────────────────────┤
│  ✕ intent_7c21 DITOLAK — tidak di-sequence, balance tetap. │
│                                                            │
│  Alasan (authoritative, dikirim ke holder):               │
│    ⛔ available balance kurang setelah lock                 │
│       (butuh 1.008.500, tersedia 940.000 fine_mg)          │
│                                                            │
│  Kemungkinan alasan reject lain:                           │
│    • signature/key version tidak valid                     │
│    • account_seq bukan berikutnya (stale/gap)             │
│    • binding sender/recipient suspended                    │
│    • fee policy hash tidak cocok                           │
│    • intent expired                                        │
│    • identity mismatch (pubkey tanpa binding)             │
│                                                            │
│  Sisi holder: banner alasan reject →                       │
│    [ Transfer states ](../../10-member/00-holder/70-transfer-states.md) │
╰──────────────────────────────────────────────────────────╯
```

## Catatan UX

- **Alasan reject wajib eksplisit & authoritative** — holder harus tahu persis
  kenapa (balance/signature/seq/policy/binding), bukan "gagal". Ini dikirim
  sebagai rejection resmi, bukan cuma teks UI.
- **Reject tidak mengubah balance** dan tidak menghabiskan `intent_id` — holder
  bisa perbaiki lalu re-sign intent baru. Tapi **timeout ≠ reject**: kalau hasil
  ambigu, holder query `intent_id` sama, jangan buat intent baru.
- **Commit selalu lewat sequencer**: layar ini memutuskan "boleh/tidak"; block
  aktual di-append di [`20-ledger-sequencer.md`](20-ledger-sequencer.md) —
  keduanya satu transaksi issuer atomic.
- **Fee gram-native ditampilkan sebagai bagian intent**, bukan langkah terpisah
  — issuer memverifikasi payee `asset_network_fee` + issuer_fee cocok policy,
  tidak menambahkannya sendiri.
