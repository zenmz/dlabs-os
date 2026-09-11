# Mockup — Redemption Validate (Sisi Issuer)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#redemption).
> Rujukan: [`../../../50-redemption.md`](../../../50-redemption.md#state-machine).

Ini **console operator/issuer** — sisi validasi & burn dari alur redemption.
Sisi holder (form redemption fisik/fiat, status berjalan, abort) ada di
[`../../10-member/00-holder/90-redemption.md`](../../10-member/00-holder/90-redemption.md).
Handover fisik (pilih lot, bukti serah-terima) milik custodian di
[`../40-custodian/30-redemption-fulfillment.md`](../../20-pool/40-custodian/30-redemption-fulfillment.md).

Peran issuer di sini: **validasi member + balance → Locked → Approved**, lalu
setelah bukti `FulfillmentReceipt` custodian masuk → **burn liability**
(`Committed`). Issuer tidak pernah menyerahkan logam sendiri (itu custodian),
dan tidak bisa burn sebelum ada bukti fulfillment.

## Validasi & lock

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Redemption #RD-2026-0142       │
├──────────────────────────────────────────────────────────┤
│  Requested ● → Locked ○ → Approved ○ → Fulfilled ○ → Committed ○ │
│                                                            │
│  Member:  Siti Aminah   Account: acct_7d10…               │
│  Mode:    physical   Bentuk: Koin 1 gram                  │
│  Gross debit:      1.000.000 fine_mg                       │
│  Handling (fab):       3.000 fine_mg                       │
│  Delivered fisik:    997.000 fine_mg                       │
│                                                            │
│  ┌─ Gate validasi ──────────────────────────────────────┐ │
│  │ ✓ member + binding aktif                              │ │
│  │ ✓ holder_signature valid pada RedemptionOrder        │ │
│  │ ✓ available balance ≥ gross_debit (1.000.000)        │ │
│  │ ✓ minimum redemption terpenuhi (≥ 500.000)           │ │
│  │ ✓ redemption_id unik (cegah double fulfillment)      │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│         [ Tolak → Aborted ]   [ Append redemption_lock → ]│
╰──────────────────────────────────────────────────────────╯
```

Append `redemption_lock` memindahkan state ke **Locked** — saldo dikunci (masih
milik holder, tapi tidak bisa dibelanjakan) sementara custodian menyiapkan
fulfillment.

## Approved — order siap, custodian dilibatkan

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Redemption #RD-2026-0142       │
├──────────────────────────────────────────────────────────┤
│  Requested ✓ → Locked ✓ → Approved ● → Fulfilled ○ → Committed ○ │
│                                                            │
│  ✓ Balance dikunci (redemption_lock)                       │
│  ✓ Form/terms disepakati (delivery_or_payment_terms_hash)  │
│  ⋯ Menunggu custodian memilih lot + handover               │
│                                                            │
│  Handover fisik ada di sisi custodian →                    │
│    [ Fulfillment ](../40-custodian/30-redemption-fulfillment.md) │
╰──────────────────────────────────────────────────────────╯
```

## Fulfilled → Committed — burn liability

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Redemption #RD-2026-0142       │
├──────────────────────────────────────────────────────────┤
│  Requested ✓ → Locked ✓ → Approved ✓ → Fulfilled ● → Committed ○ │
│                                                            │
│  ✓ FulfillmentReceipt diterima:                            │
│    • ditandatangani member penerima                        │
│    • ditandatangani custodian                              │
│    • lot: lot_2026-07-25-004                               │
│                                                            │
│  Burn: liability & reserve turun sebesar delivered_fine_mg │
│    (997.000 fine_mg). Handling fee logam tetap jadi        │
│    liability payee (tidak ikut burn).                       │
│                                                            │
│  ✍ Append redemption_commit → block                        │
│                                                            │
│  ✅ Committed — klaim 997.000 fine_mg keluar dari custody.  │
╰──────────────────────────────────────────────────────────╯
```

## Fiat redemption (buyback) — validasi quote & payment

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Redemption Fiat #RD-…0143      │
├──────────────────────────────────────────────────────────┤
│  Mode: fiat (buyback eksternal)                            │
│  Quote: IDR gross Rp 1.850.000  spread 1,2%  net 1.827.800 │
│                                                            │
│  ⋯ fine_mg di-lock; burn commit HANYA setelah payment      │
│    evidence hash final (pembayaran member↔issuer langsung).│
│  ✓ payment evidence diterima → append burn commit.         │
╰──────────────────────────────────────────────────────────╯
```

## Aborted — cancel/timeout sebelum fulfillment

```text
│  ✕ #RD-2026-0142 dibatalkan sebelum Fulfilled →            │
│    redemption_unlock. Saldo holder tersedia penuh lagi.     │
│                                                            │
│  ⚠ Setelah Fulfilled (bukti handover ada) TIDAK bisa       │
│    unlock biasa — lost/damaged mengikuti custody incident.  │
```

## Catatan UX

- **Burn hanya setelah bukti fulfillment** — issuer tidak boleh menurunkan
  liability sebelum `FulfillmentReceipt` (fisik) atau payment evidence (fiat)
  benar-benar ada. Ini titik di mana klaim jadi kepemilikan fisik/fiat aktual.
- **Delivered vs gross dipisah jelas**: yang di-burn adalah `delivered_fine_mg`
  (logam yang benar-benar keluar), bukan gross debit — handling fee logam tetap
  jadi liability payee, jangan digabung angkanya.
- **redemption_id unik = anti double-fulfillment**: console harus menampilkan id
  dan status lock supaya operator tidak memproses order yang sama dua kali.
- **Lock ≠ burn**: state `Locked` cuma membekukan saldo (masih milik holder);
  saldo baru benar-benar hilang di `Committed`. UI harus membedakan keduanya
  supaya operator tak mengira saldo sudah "hilang" saat baru Locked.
