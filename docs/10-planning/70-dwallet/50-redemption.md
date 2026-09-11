# Redemption Physical/Fiat — Holder Assets

> Bagian dari klaster [`README.md`](README.md).

## Redemption bukan cara DLabs "dibayar" — itu cara DLabs ambil fisik

Network/settlement fee DLabs default sudah lunas sebagai `fine_mg` credit
atomic di block transaksi (mode `asset_credit`, lihat
[`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md)) — bukan
lewat redemption. Redemption pada dokumen ini terutama untuk balance logam
holder biasa.

DLabs memakai flow redemption yang **sama persis** hanya kalau DLabs
sendiri mau mengubah akumulasi fee credit-nya jadi logam fisik (jual,
lebur, dst) — bukan mekanisme pembayaran fee. Kalau pool memilih mode fiat
opsional (`fiat_issuer_batch`/`fiat_direct`) alih-alih default, fee DLabs
malah **tidak** melalui redemption maupun `fine_mg` sama sekali — jalannya
lewat `FeeBillingLedger` terpisah.

## State machine

```mermaid
stateDiagram-v2
    [*] --> Requested
    Requested --> Locked: issuer validates member + balance
    Locked --> Approved: quote/form ready
    Approved --> Fulfilled: custodian/payment evidence
    Fulfilled --> Committed: burn liability
    Locked --> Aborted: reject/timeout -> unlock
    Approved --> Aborted: cancel before fulfillment
    Committed --> [*]
    Aborted --> [*]
```

## `RedemptionOrder`

```text
RedemptionOrder {
  redemption_id,
  pool_id,
  issuer_id,
  member_id,
  account_id,
  wallet_binding_ref,
  asset_spec_id,
  mode: physical | fiat,
  purpose: holder_redemption | asset_fee_redemption,
  gross_debit_fine_mg,
  delivered_fine_mg,
  asset_handling_fee_credits[],
  fiat_handling_fee?,
  source_lock_tx_ref,
  delivery_or_payment_terms_hash,
  expires_at,
  holder_signature,
  issuer_signature
}
```

Untuk handling fee logam:

```text
gross_debit_fine_mg
  = delivered_fine_mg + sum(asset_handling_fee_credits.fine_mg)
```

Fiat handling fee tidak masuk persamaan fine mass.

## Physical redemption holder

1. Holder memilih account, fine mass, bentuk, dan pickup/shipping.
2. Wallet menampilkan owner, gross debit logam, handling fee fiat/logam, dan net
   fisik.
3. Holder sign order.
4. Issuer validasi binding dan append `redemption_lock` — **(pool ber-bond)
   langkah ini membooking `gross_debit_fine_mg` ke `at_risk_fine_mg`
   proyeksian** (§Action v1 `redemption_lock`,
   [`30-asset-chain-schema.md`](30-asset-chain-schema.md#action-v1)). Kalau
   node menolak block ini karena melewati `exposure_cap_fine_mg` (validasi
   #14/#17), redemption berhenti **di sini** — langkah 5-6 di bawah (fisik,
   ireversibel) tidak boleh berjalan sebelum `redemption_lock` diterima
   sebagai block canonical. Ini mencegah handover fisik ireversibel yang
   kemudian ternyata tak bisa di-commit karena cap.
5. Custodian memilih lot/form — **wajib hanya dari lot `custody_status =
   eligible`** (exclude `bonded`/`quarantined`/`in_transfer`,
   [`25-physical-verification.md`](25-physical-verification.md#reservelotattestation)).
   Lot yang sedang mengunci `QuorumBond` tidak boleh keluar lewat
   fulfillment — kalau terkuras, bond jadi un-backed tanpa terdeteksi
   ledger sampai `bond_slash` dieksekusi dan lotnya kosong.
6. Handover/delivery menghasilkan `FulfillmentReceipt` bertanda tangan member
   penerima + custodian.
7. Issuer append `redemption_commit`; liability dan reserve turun sebesar
   `delivered_fine_mg`. Karena eksposur sudah dibooking di langkah 4,
   langkah ini melepas booking jadi final — bukan menambah eksposur baru.
8. Jika handling fee logam dipakai, credit-nya tetap menjadi liability payee.

## Fiat redemption holder

Fiat redemption adalah buyback eksternal:

- issuer memberi quote currency/gross/spread/net/expiry;
- ledger mencatat fine-mg lock/burn dan payment evidence hash;
- payment account disampaikan langsung member↔issuer;
- burn commit setelah payment final atau escrow condition terpenuhi.

## DLabs redeem fee credit-nya (mode `asset_credit`, default)

Karena fee DLabs default sudah gram-native:

- fee credit masuk wallet binding milik member DLabs, akumulasi otomatis
  tiap transaksi;
- balance itu dapat diredeem memakai flow holder yang sama persis di atas —
  ini titik DLabs mengubah klaim jadi kepemilikan fisik aktual (lihat
  [`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md#kenapa-dlabs-benar-benar-memegang-gram-meski-fisik-ada-di-custody-pool));
- tidak ada shortcut admin mengambil reserve;
- `purpose: asset_fee_redemption` menandai sumbernya;
- fulfillment receipt + redemption commit wajib tersedia.

Bagian ini tidak berlaku kalau pool memilih mode fiat opsional — fee DLabs
di situ tidak pernah masuk `fine_mg` sama sekali.

## Abort/dispute

- Sebelum fulfillment: cancel/expiry → `redemption_unlock`.
- Sesudah fulfillment proof: tidak boleh unlock biasa.
- Lost/damaged delivery mengikuti custody incident flow.
- Unique redemption id + lot lock mencegah double fulfillment.
- Jika issuer gagal setelah handover, recovery quorum dapat finalisasi memakai
  pre-authorized order + fulfillment proof.

## Dari klaim pecahan fungible ke bar fisik diskrit

Saldo holder adalah klaim `fine_mg` **fungible** atas pooled lots, bukan bar
serial tertentu (lihat
[`25-physical-verification.md`](25-physical-verification.md#model-kepemilikan-fisik)).
Fisik itu diskrit (bar/coin/grain punya ukuran tetap dari
`AssetSpec.redemption_form`), jadi redemption menjembatani keduanya begini:

1. Holder memilih `redemption_form` yang tersedia di `AssetSpec`.
2. Custodian memenuhi dari lot pool mana pun yang cukup **dengan
   `custody_status = eligible`** — holder **tidak berhak atas serial
   tertentu**, cuma atas `fine_mg` dari spec itu (justru karena
   kepemilikannya pooled). Ini yang membuat lot fisik tidak perlu dipecah
   per holder sebelum redemption. Lot `bonded` dikecualikan dari
   pemilihan ini (§Physical redemption holder langkah 5 di atas).
3. Kalau `fine_mg` holder tidak jatuh pas ke kelipatan bentuk diskrit:
   - **fabrikasi** — holder bayar fabrication fee untuk mencetak bentuk yang
     pas dengan jumlahnya (opsi ini dipublikasikan pool policy); atau
   - **residual** — holder ambil bentuk diskrit terbesar yang muat, sisanya
     tetap sebagai `fine_mg` di wallet (lihat §Minimum dan residual).
4. `delivered_fine_mg` = fine mass fisik yang benar-benar keluar; liability &
   reserve turun tepat sebesar itu (bukan sebesar bentuk yang diminta).

Karena backing pool berkurang persis `delivered_fine_mg`, coverage seluruh
holder lain tidak terganggu — tidak ada holder yang "kehilangan bar-nya"
karena memang tidak ada bar yang tersegregasi atas namanya.

## Minimum dan residual

- Bentuk fisik mempunyai ukuran minimum.
- Residual fine mg tetap di wallet.
- Tidak ada pembulatan diam-diam.
- Pool policy mempublikasikan minimum, fabrication option, handling fee, dan SLA.
