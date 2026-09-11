# Mockup — Redemption Fulfillment

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#redemption).
> Rujukan: [`../../../50-redemption.md`](../../../50-redemption.md).

Layar ini sisi **custodian** dalam redemption fisik — tahap `Fulfilled`. Holder
sudah mengajukan dan issuer sudah memvalidasi member + balance + memilih lot
([`../10-issuer/40-redemption-validate.md`](../10-issuer/40-redemption-validate.md)).
Tugas custodian: menyiapkan logam (handover bar yang ada atau fabrikasi pecahan),
menyerahkan fisik, dan menandatangani `FulfillmentReceipt` bersama penerima.
Interface **portal off-ledger tanpa wallet** — custodian menyerahkan logam, bukan
mengurangi saldo (burn liability terjadi di sisi issuer setelah bukti handover
ada). Poin fungibility penting: holder memegang **pecahan pool of lots**, bukan
bar serial tertentu — jadi holder **tak berhak menuntut serial spesifik**;
custodian memilih/memfabrikasi bar diskrit yang setara massa.

## Antrean fulfillment (approved → menunggu custodian)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — Antrean Redemption            │
├──────────────────────────────────────────────────────────┤
│  Order              Net fisik      Bentuk        Status     │
│  ─────────────────────────────────────────────────────────  │
│  RD-2026-0142      997.000 mg    Koin 1 g     ● approved   │
│  RD-2026-0139    1.994.000 mg    Bar 2 g      ⋯ fabrikasi  │
│  RD-2026-0131      498.500 mg    Grain        ✓ fulfilled  │
│                                                            │
│  [ Buka order → ]                                          │
╰──────────────────────────────────────────────────────────╯
```

## Handover / fabrikasi bar

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — Fulfillment RD-2026-0142      │
├──────────────────────────────────────────────────────────┤
│  Requested ✓ → Locked ✓ → Approved ✓ → Fulfilled ● →        │
│  Committed ○  (burn di sisi issuer)                         │
│                                                            │
│  Net fisik diserahkan:  997.000 fine mg  (≈ 0,997 g)       │
│  Bentuk diminta:        Koin 1 gram                        │
│  Metode:                Kirim ke alamat holder             │
│                                                            │
│  ┌─ Pemilihan/fabrikasi logam ──────────────────────────┐ │
│  │  Holder TIDAK berhak serial tertentu (pecahan pool).  │ │
│  │  Sumber lot:   lot_2026-07-25-004 (custodian pilih)   │ │
│  │  Bar/koin keluar:  KOIN-BDG-2026-0912  (1 g, 997 mg   │ │
│  │                    fine setelah spec)                  │ │
│  │  Handling/fabrikasi fee: 3.000 fine mg (off-ledger)   │ │
│  └───────────────────────────────────────────────────┘   │
│                                                            │
│  Evidence:  [ 📷 foto koin+segel ]  [ 📄 surat jalan ]       │
│                                     [ Lanjut ke receipt → ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: panel fabrikasi menegaskan invarian fungibility — "holder tidak
berhak serial tertentu", custodian yang memilih lot & bar. Ini mencegah harapan
keliru bahwa redemption mengembalikan bar spesifik yang "dulu disetor".

## FulfillmentReceipt — dual-sign penerima + custodian

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — FulfillmentReceipt            │
├──────────────────────────────────────────────────────────┤
│  Order: RD-2026-0142                                       │
│  Diserahkan:  KOIN-BDG-2026-0912  ·  997.000 fine mg       │
│                                                            │
│  [ ✓ Sign — Penerima (holder) ]  [ ✍ Sign — Custodian ]     │
│                                                            │
│  Setelah 2/2: bukti handover terekam →                     │
│  issuer commit burn liability → order Committed.           │
│  ⚠ Sesudah Fulfilled, order TIDAK bisa unlock biasa —       │
│    lihat ../../../50-redemption.md#abortdispute.           │
│                                     [ Terbitkan receipt ]  │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: `FulfillmentReceipt` dual-sign (penerima + custodian) adalah bukti
handover yang mengunci order — begitu ada, tidak ada lagi "batal biasa", hanya
jalur dispute. Custodian tidak menyentuh saldo; burn dilakukan issuer setelah
receipt ini.

## Fulfilled → Committed (dilihat custodian)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — RD-2026-0142                  │
├──────────────────────────────────────────────────────────┤
│  ✅ Fulfilled — 997.000 fine mg keluar dari custody         │
│                                                            │
│  FulfillmentReceipt:  ✓ penerima  ✓ custodian              │
│  Lot sumber:  lot_2026-07-25-004  (saldo lot berkurang)    │
│  Issuer:  ⋯ menunggu commit burn liability                 │
│                                                            │
│  Sisi holder: ../../10-member/00-holder/90-redemption.md   │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: custodian melihat logam "keluar dari custody" dan lot berkurang, tapi
status akhir (Committed) menunggu issuer — pembagian peran jelas: custodian
menyerahkan fisik, issuer membakar liability.
