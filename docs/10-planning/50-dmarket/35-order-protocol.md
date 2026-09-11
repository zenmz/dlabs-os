# Protokol Order P2P

> Bagian dari klaster [`README.md`](README.md). Katalog/offer/bootstrap ada di
> [`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md).
> Pembayaran tetap manual; protokol ini membawa order, status, dan LicenseBundle.

> **Koreksi & status implementasi (2026-07-28/29, Fase 6B):** protokol ini
> **sudah diimplementasikan** — lihat
> [`../../00-reference/60-licensing.md`](../../00-reference/60-licensing.md)
> §"Isi (Fase 6B — Order Protocol P2P)". Dua koreksi thd draft di bawah:
> 1. **`buyer_node_pubkey`/`signature_by_buyer_node` BUKAN identitas P2P
>    endpoint literal** — tak ada jalur PHP memperoleh signature dari private
>    key node P2P (key itu cuma hidup di proses daemon Rust, `GET /identity`
>    cuma expose `endpoint_id` publik, tak ada endpoint sign generik — dan
>    `15-threat-model.md` eksplisit melarang "arbitrary-sign API"). Buyer
>    memakai **role KeyVault baru `buyer`** (pola sama admin/reseller/
>    release-signer, `packages/dmarket-licensing-kit/src/KeyVault/`) — key
>    terpisah dari identitas transport, murni PHP, Rust tak disentuh.
> 2. **`buyer_reply_address.signature_by_endpoint_key` DIHAPUS** — redundan
>    thd `signature_by_buyer_node` yang menandatangani SELURUH payload
>    `OrderRequest` (termasuk field `buyer_reply_address` di dalamnya).
>    `endpoint_id` di situ tetap ada murni sbg alamat transport mailbox
>    (dipakai bind lisensi ke device via `LicensePayload.nodePubkey`),
>    bukan diverifikasi terpisah.
>
> `MarketStore`/`ProductDefinition`/`VendorOffer` (katalog signed nyata,
> `32-market-catalog-and-discovery.md`) **belum diimplementasikan** — Fase
> 6B pakai `offer_hash`/`accepted_terms_hash`/`product_id` SINTETIS (operator
> mengisi manual via CLI, tak diverifikasi thd katalog). Itu slice 6A
> terpisah, next-step.

## Generic encrypted mailbox — kontrak kernel SUDAH diimplementasikan (2026-07-25)

Order buyer→vendor tidak boleh masuk broadcast store. Relay chat v1 dibangun
utk payload chat (`persist_message` + event chat), sehingga DMarket DILARANG
bergantung pada plugin DChat atau menyelundupkan JSON order sebagai pesan
chat. Kebutuhan ini **bukan lagi gap kernel** — sudah diimplementasikan
sebagai standar kernel resmi `ctx.p2p.mailbox`, didefinisikan di
[`30-p2p-mesh-fabric.md` §8](../30-p2p-mesh-fabric.md#8-lapisan-ketiga-ctxp2pmailbox--mailbox-generik-point-to-point-2026-07-25-diimplementasikan)
(kontrak lengkap + alasan desain) dan
[`00-reference/50-workspace/70-p2p/40-mailbox.md`](../../00-reference/50-workspace/70-p2p/40-mailbox.md)
(detail teknis ALPN/wire). **DWallet adalah konsumen kedua** kontrak yang sama
(lihat [`70-dwallet/35-transaction-protocol.md`](../70-dwallet/35-transaction-protocol.md)
poin 5) — DMarket bukan satu-satunya alasan mailbox ini ada.

```text
ctx.p2p.mailbox("dmarket").send(recipient, type, id, payload)
ctx.p2p.mailbox("dmarket").on(handler)   // handler({type, id, payload})
```

Sifat yang SUDAH terverifikasi (bukan lagi janji desain):

- dial langsung bila recipient online, fallback store-and-forward relay
  opaque bila offline (diuji: offline → online lagi → terkirim otomatis lewat
  tick periodic, tanpa resend manual);
- idempoten berdasarkan `(app,id)` — payload duplikat dari jalur direct+relay
  di-drop diam-diam;
- delivery receipt (event `delivered`, topic `mailbox:{app}:{id}`);
- tidak muncul di conversation history DChat (diverifikasi tak masuk
  `/crdt/messages`);
- cap ukuran/TTL/kuota sama levelnya dgn relay chat (proxy relay TIDAK PERNAH
  tahu isi `app`/`payload` — semua terenkripsi di dalam plaintext yang
  dikirim, bukan cuma payload-nya saja).

Ini extension kernel P2P (`daemons/p2p/src/mailbox.rs`), bukan endpoint HTTP
publik — modul berdiri sendiri, tidak menyambung ke relay/store chat sama
sekali (kernel tidak pernah tahu arti `app`/`type` DMarket vs DWallet vs
plugin lain, murni kurir opaque).

**Yang BELUM dikerjakan** (di luar scope implementasi kernel ini): sisi domain
DMarket sendiri (skema `OrderRequest`/`Accepted`/`PaymentReported`, validasi
bisnis order) — itu tetap menunggu Fase 0-3 lain di
[`70-next-steps.md`](70-next-steps.md) selesai dulu.

## Order state machine

```mermaid
stateDiagram-v2
    [*] --> Submitted
    Submitted --> Accepted: seller accepts + payment instructions
    Submitted --> Rejected: seller rejects
    Accepted --> PaymentReported: buyer reports transfer
    PaymentReported --> Approved: seller verifies manually
    PaymentReported --> PaymentProblem: mismatch
    PaymentProblem --> PaymentReported: buyer corrects
    Approved --> Delivered: LicenseBundle receipt
    Submitted --> Cancelled: buyer cancels
    Accepted --> Expired: payment deadline
```

`Approved` harus idempoten: satu order tidak boleh menghasilkan dua license issue.

## Wire objects

### `OrderRequest`

```text
{
  order_id,
  offer_hash,
  seller_endpoint_id,
  signer_endpoint_binding_hash,
  buyer_node_pubkey,
  requested_product_id,
  requested_kind,
  requested_term_days,
  accepted_terms_hash,
  buyer_reply_address: {
    endpoint_id,
    encryption_pubkey,
    valid_until,
    signature_by_endpoint_key
  },
  buyer_note | null,
  created_at,
  nonce,
  signature_by_buyer_node
}
```

`buyer_reply_address` diperlukan karena seller signer key berbeda dari transport
key dan seller belum tentu punya buyer di ContactStore. Seller memverifikasi
signature endpoint sebelum mengenkripsi jawaban/LicenseBundle.
`accepted_terms_hash` wajib sama dengan ProductDefinition/offer yang direferensikan.

### `OrderAccepted`

```text
{
  order_id,
  accepted_offer_hash,
  amount_minor,
  currency,
  payment_deadline,
  payment_instructions,       // encrypted mailbox payload only
  signature_by_seller_signer
}
```

### `PaymentReported`

```text
{
  order_id,
  transfer_reference,
  transfer_time_claimed,
  amount_claimed,
  proof_blob_id | null,       // encrypted blob transfer, local retention policy
  signature_by_buyer_node
}
```

### `OrderApproved`

```text
{
  order_id,
  approval_id,
  license_id,
  license_event_hash,
  approved_at,
  signature_by_seller_signer
}
```

LicenseBundle dikirim sebagai message berikutnya/attachment. Bukti transfer tidak
masuk License Forest.

## Alur end-to-end

```mermaid
sequenceDiagram
    participant B as Buyer
    participant V as Admin/Reseller
    participant M as P2P Mailbox/Relay
    participant L as License Forest

    B->>B: Pilih signed offer + current node pubkey
    B->>M: OrderRequest encrypted
    M->>V: Deliver (direct/relay)
    V->>M: OrderAccepted + payment instructions
    M->>B: Deliver
    Note over B,V: Transfer uang manual di luar sistem
    B->>M: PaymentReported (+ optional proof blob)
    M->>V: Deliver
    V->>V: Verifikasi transfer manual
    V->>L: Append signed issue event
    V->>M: OrderApproved + LicenseBundle
    M->>B: Auto-import + verify
    B->>M: Delivery receipt
```

## Data lokal operator

DMarket admin/reseller menyimpan local-only order DB:

- wire object + signature;
- status state machine;
- payment notes/proof retention;
- approval→event mapping;
- audit log siapa/kapannya (single-user lokal);
- retry/delivery status.

Data ini **bukan** CRDT global. Backup tetap tanggung jawab device operator.

## Refund

Refund otomatis keluar scope. Bila operator melakukan refund di luar sistem:

1. catat local payment note;
2. terbitkan `revoke` reason `refund`;
3. kirim status ke buyer;
4. kuota reseller tidak kembali.

## Terminal state ditentukan vertikal (2026-08-06)

> **TERIMPLEMENTASI (M0, 2026-08-06).** Protokol bersama pindah ke core
> `App\Commerce\Order\*` (`OrderService` + `OrderMessenger` + `OrderRecords` +
> `OrderStateMachine` per-vertikal + `OrderVertical`); ujung vertikal lisensi
> pindah ke `DLabs\DMarketLicensingKit\Order\LicenseOrderService`
> (`approve`/`ingestApproved`/`markDelivered`). `OrderService` sekarang cuma
> menerima `(OrderMessenger, MarketStore)` — tak ada lagi jalur dari protokol
> bersama ke penerbitan lisensi. Kolom `dmarket_orders.vertical` (default
> `license`) menentukan peta transisi; order `marketplace` **tak punya** transisi
> menuju `approved`, jadi larangan itu struktural, bukan `if` yang bisa kelupaan.
> Kunci penandatangan diabstraksi `App\Commerce\SigningKey` supaya kernel commerce
> tak bergantung pada paket lisensi.

> **Koreksi M3 (2026-08-07):** kalimat "tiga langkah pertama dipakai bersama" di
> bawah benar untuk *state*-nya, tapi tidak untuk *objek*-nya. `OrderRequest` &
> `OrderAccepted` membawa `offer_hash`/`requested_kind`/`requested_term_days`/
> `accepted_terms_hash`/`signer_endpoint_binding_hash` — semuanya khas lisensi, dan
> `OrderService::submit()` me-resolve `offer_id` ke `VendorOffer` di katalog. Jadi
> vertikal marketplace mendapat wire object #1 & #2 sendiri
> (`App\Marketplace\Order\ListingOrderRequest`/`ListingOrderAccepted`); yang
> benar-benar dipakai bersama adalah `PaymentReported`, `OrderMessenger`,
> `OrderRecords`, tabel `dmarket_orders`, dan `OrderStateMachine`.
>
> M3 juga menambah kolom **`dmarket_orders.counterparty_endpoint_id`**:
> `reportPayment()`/`cancel()`/`reject()` dulu menggali lawan transaksi dengan
> `OrderRequest::fromArray($record->request_json)` — cara yang diam-diam
> mengasumsikan semua order berbentuk objek lisensi, dan pecah begitu bentuk
> request-nya berbeda. Baris lama tetap terbaca lewat jalan mundur ke `request_json`.
> Kolom `fulfillment_json` menampung ekor marketplace (shipment/delivery/sengketa).

Transport, wire envelope, idempotensi, dan tiga langkah pertama
(`Request → Accepted → PaymentReported`) **dipakai bersama** dua vertikal. Yang
berbeda adalah ujungnya:

| | Vertikal lisensi | Vertikal marketplace |
|---|---|---|
| Langkah setelah bayar | `Approved` | `Shipped → Received \| Disputed` |
| Objek yang terbit | `IssuerEvent` + `LicenseBundle` | `TradeReceipt` dua-signature |
| Efek | Entitlement aktif, `ctx.license` terbuka | Reputasi kedua pihak terbarui |
| Data privat tambahan | Bukti bayar | Bukti bayar **+ alamat/PII penerima** |

Aturan yang tetap mengikat setelah pemisahan: vertikal baru mendapat **service
ujungnya sendiri**, bukan cabang `if` di dalam alur yang menerbitkan entitlement —
kalau tidak, jalur penerbitan bisa dijalankan konteks yang tak memegang cert.
Vertikal juga ditentukan **penerima** (`ingestIncomingRequest($payload, $vertical)`),
tak pernah diambil dari isi pesan: kalau ikut kiriman, pengirim bisa menyatakan
ordernya "lisensi" dan membuka jalur `approved` untuk transaksi yang bukan lisensi.

Detail state machine barang fisik, penanganan PII, dan sengketa:
[`52-marketplace/10-fulfillment-and-disputes.md`](52-marketplace/10-fulfillment-and-disputes.md).
