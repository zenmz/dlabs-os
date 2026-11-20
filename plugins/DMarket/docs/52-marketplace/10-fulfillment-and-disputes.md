# Physical-Goods Fulfillment & Disputes

Goods-specific order flow: state machine, PII, disputes, payment, wire objects. Transport and shared state machine: [`../35-order-protocol.md`](../35-order-protocol.md).

**Code:** `App\Plugins\DMarketGoods\Order\*` (`MarketplaceOrderService`, `ListingOrderRequest`/`ListingOrderAccepted`/`Shipment`/`DeliveryConfirmation`/`DisputeNote`, `ShippingContact`/`ContactStore`/`ContactRetention`), table `dmarket_order_contacts` + columns `dmarket_orders.counterparty_endpoint_id`/`fulfillment_json`, CLI `market:order:*`.

## 1. State machine

Goods end in handover proof, not license issuance:

```text
Request ──► Accepted ──► PaymentReported ──► Shipped ──┬──► Received
                                                        └──► Disputed
       ╰──► Cancelled (from any state before Shipped)
```

| State | Signed by | Key content |
|---|---|---|
| `Request` | buyer | listing_id + listing_version, quantity, shipping region (coarse) |
| `Accepted` | seller | **final price + final shipping**, payment instructions, offer validity |
| `PaymentReported` | buyer | claim of payment + (private) proof reference |
| `Shipped` | seller | courier + tracking number (optional), ETA |
| `Received` | buyer | confirmation goods arrived |
| `Disputed` | buyer **or** seller | reason code; cancels nothing |

- An expired `Accepted` is not globally cancelled; it stops being continuable where the local clock passed (no trusted time).
- `Received` MUST come from the buyer.
- `Disputed` may follow `Shipped` or `Received`.
- Transitions are idempotent on `order_id` (mailbox is at-least-once).

## 2. What is signed at the end

On `Received` (or when both close a dispute) each side issues a `TradeReceipt` ([`../38-reputation-and-trust-graph.md`](../38-reputation-and-trust-graph.md)). No `IssuerEvent`, `LicenseBundle`, or entitlement.

## 3. PII — the most sensitive part

- Address, recipient name, phone go only via encrypted mailbox, only after `Accepted`, never into a feed ([`05-cross-vertical-invariants.md`](../05-cross-vertical-invariants.md)). Tracking number is soft PII: same.
- Public order objects carry only hashes.
- Sellers MUST NOT republish addresses; UI MUST NOT offer a way (no "share order details" button).
- The address lives only in `dmarket_order_contacts`; only `contact_hash` circulates in signed objects.
- Sending is an explicit buyer action (`market:order:contact`), not automatic on `Accepted` (else the seller triggers disclosure and the buyer cannot back out after seeing the final price). Contact arriving before `Accepted` is not stored.
- Retention: while the order runs + dispute window; purge deletes content and keeps the hash.

## 4. Disputes: recorded, not ruled

The system holds no funds, cancels nothing, and rules on nothing. It:

1. Either party issues a signed `Disputed` with a reason code (`tidak-sampai`, `tidak-sesuai`, `rusak`, `lainnya`).
2. The counterparty may issue a signed response.
3. If both agree it is settled, each issues a `TradeReceipt` with the agreed `outcome`.
4. If they disagree, the dispute stays open forever, itself a reputation signal.

UI MUST explain this before the buyer pays ([`../02-ecosystem-concept.md`](../02-ecosystem-concept.md) §4).

## 5. Payment

100% manual, outside the system; instructions go via mailbox. UI MUST state that the party paying first bears full risk; reputation raises the cost of fraud, it does not remove it.

## 6. Fixed limits

- `Shipped` without tracking is allowed (`Shipment.carrier`/`tracking_ref` optional); requiring them excludes self-delivery and COD.
- Seller unilateral cancel after `PaymentReported` = `Disputed`; no `RefundClaimed` status (it would imply the system handles refunds).
- PII retention = 90 days from the terminal state (`ContactRetention::WINDOW_SECS`); purge is manual (`market:order:purge-contact`), since deletion should be deliberate.

## 7. Wire objects

Own wire objects: the shared `OrderRequest` resolves `offer_id` to a license `VendorOffer` and carries license-only fields (`offer_hash`, `requested_kind`, `requested_term_days`, `accepted_terms_hash`, `signer_endpoint_binding_hash`); reusing it would sign meaningless fields. The goods path starts from `Listing`.

| Object | Issuer | Notes |
|---|---|---|
| `ListingOrderRequest` | buyer | `listing_content_hash` pins the exact listing version the buyer saw |
| `ListingOrderAccepted` | seller | `item_minor` & `shipping_minor` **separate** — shipping is the most disputed, and a combined total cannot be proven |
| `PaymentReported` | buyer | used **as-is** from the shared protocol (content is vertical-neutral) |
| `Shipment` | seller | optional tracking; carries `contact_hash`, not the address |
| `DeliveryConfirmation` | buyer | enforced via `OrderRecords::require(..., 'buyer')` |
| `DisputeNote` | both | `kind: open\|response`, only `note_hash` — text via mailbox |

Shared: `OrderMessenger` (known-contact gate), `OrderRecords`, table `dmarket_orders`, `OrderStatus`, `OrderStateMachine` — with the `marketplace` branch filled (`payment_reported→shipped`, `shipped→received|disputed`, `received→disputed`, `disputed` is a **dead end**).

`reportPayment()`/`cancel()`/`reject()` read the counterparty from `dmarket_orders.counterparty_endpoint_id`, not `request_json`.
