# Mockup — Ledger Sequencer (Sisi Issuer)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#transfer-intra-pool).
> Rujukan: [`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#state-machine).

Ini **console operator/issuer** — jantung peran sequencer. `PoolLedger` adalah
rantai block append-only; issuer satu-satunya pihak yang boleh **mengurutkan**
(menetapkan `sequence`) dan menandatangani block. Layar ini bukan tempat
memutuskan validitas transaksi tunggal (itu di
[`30-transfer-finalize.md`](30-transfer-finalize.md)) — ini **view keadaan
rantai**: head terbaru, antrean intent, idempotensi, dan checkpoint.

Prinsip yang layar ini buat kelihatan: **issuer harus online untuk finalisasi**
— offline hanya bikin intent `queued`, tidak ada finality holder-ke-holder tanpa
issuer. `account_seq` harus tepat berikutnya; `intent_id` idempoten; block tidak
pernah dihapus, cuma di-append.

## Head ledger + antrean

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Pool Ledger (koperasi-bandung)  │
├──────────────────────────────────────────────────────────┤
│  Epoch: 3    Head sequence: #48.211    Status: ● ONLINE    │
│  Last checkpoint: chk_2026-07-25-1000  (cutoff #48.180)    │
│                                                            │
│  ┌─ Block terbaru ──────────────────────────────────────┐ │
│  │ #48.211  transfer   Budi→Rani     committed  10:42:07 │ │
│  │ #48.210  mint       →Siti         committed  10:41:55 │ │
│  │ #48.209  transfer   Rani→Andi     committed  10:41:12 │ │
│  │ #48.208  account_open →acct_9f3a  committed  10:40:03 │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ┌─ Antrean intent (belum di-sequence) ─────────────────┐ │
│  │ ⋯ intent_7c21  transfer  Andi→Budi   siap validasi   │ │
│  │ ⋯ intent_7c20  redemption Siti       menunggu lock    │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│                        [ Append block berikutnya (#48.212)]│
╰──────────────────────────────────────────────────────────╯
```

## Append block — sekuensing

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Append Block #48.212           │
├──────────────────────────────────────────────────────────┤
│  Intent:      intent_7c21  (transfer Andi→Budi)           │
│  account_seq: Andi #312  →  #313 (tepat berikutnya)  ✓     │
│  intent_id:   belum pernah di-sequence (idempoten)  ✓      │
│                                                            │
│  Isi block (materialized atomic):                          │
│    debit  Andi        1.008.500 fine_mg                    │
│    credit Budi        1.000.000 fine_mg                    │
│    credit issuer_fee      5.000 fine_mg                    │
│    credit DLabs (net)     3.500 fine_mg                    │
│    Σ debit = Σ credit  ✓                                    │
│                                                            │
│  ✍ Sign block sebagai issuer → append + return receipt     │
│                                                            │
│  ✅ #48.212 committed — receipt dikirim ke holder.          │
╰──────────────────────────────────────────────────────────╯
```

## Idempotensi — intent_id berulang

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Idempoten Guard                │
├──────────────────────────────────────────────────────────┤
│  intent_7c21 masuk lagi (retry client / timeout jaringan).│
│                                                            │
│  ✓ Sudah di-sequence di block #48.212.                     │
│  → Kembalikan receipt LAMA, TIDAK append block kedua.      │
│                                                            │
│  ⚠ Kalau payload beda untuk intent_id sama → tandai        │
│    CONFLICT, tolak, tidak commit apa pun.                   │
╰──────────────────────────────────────────────────────────╯
```

## Checkpoint — cutoff sequence

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Checkpoint                     │
├──────────────────────────────────────────────────────────┤
│  Buat checkpoint baru sampai head #48.212.                 │
│                                                            │
│  Cutoff sequence:  #48.212                                 │
│  Cakupan:          #48.181 … #48.212  (32 block)          │
│  Materialized-state root:  ms_root_4f1a…                   │
│  Direplikasi ke: auditor, monitor, member (korroborasi)   │
│                                                            │
│  ✍ Sign checkpoint → chk_2026-07-25-1045                   │
╰──────────────────────────────────────────────────────────╯
```

## Offline — hanya queue, bukan finalisasi

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Pool Ledger                    │
├──────────────────────────────────────────────────────────┤
│  ⚠ Status: ○ OFFLINE — sequencing dijeda.                  │
│                                                            │
│  Intent baru masuk antrean sebagai queued, TIDAK           │
│  di-sequence, TIDAK final. Balance tidak berubah.          │
│  Begitu online, antrean diproses dengan intent_id sama     │
│  (idempoten). Ini kondisi normal, BUKAN insiden fork.      │
│                                                            │
│  Sisi holder: banner "menunggu issuer online" →            │
│    [ Transfer states ](../../10-member/00-holder/70-transfer-states.md) │
╰──────────────────────────────────────────────────────────╯
```

## Catatan UX

- **Head + checkpoint selalu terlihat**: operator perlu tahu sequence terakhir
  dan cutoff checkpoint terakhir sekilas — ini basis untuk memverifikasi tidak
  ada gap/fork.
- **account_seq & intent_id ditampilkan di layar append**, bukan disembunyikan —
  keduanya adalah gate idempotensi yang mencegah double-spend dan replay.
- **Konflik payload = stop**, bukan "pakai yang terbaru". Console menandai
  conflict dan menolak; resolusi lewat re-sign holder, bukan keputusan operator.
- **Offline vs fork dibedakan tegas** di UI: offline = antrean tenang (kuning),
  fork = suspension merah (lihat banner di
  [`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md)).
  Jangan campur — panik yang salah bikin operator overreact ke outage normal.
