# P2P Order Protocol

Order wire objects, state machine, and flow (one state machine, per-vertical tails). Read when touching `plugins/DMarket/src/order.rs`, the order mailbox, or approval. Payment stays manual.

Limits:

1. `buyer_node_pubkey`/`signature_by_buyer_node` is not the P2P endpoint identity: the node key never leaves the core P2P node, which exposes no arbitrary-sign API. The buyer uses KeyVault role `buyer` (`crates/dlabs-keyvault`).
2. `buyer_reply_address.signature_by_endpoint_key` does not exist (redundant with `signature_by_buyer_node`); its `endpoint_id` is only the mailbox transport address.

## Generic encrypted mailbox (kernel contract)

Orders MUST NOT enter a broadcast store, and DMarket is FORBIDDEN to depend on DChat or send order JSON as chat messages. Use the guest mailbox hostcall (contract: `docs/00-reference/50-workspace/70-p2p/40-mailbox.md`). DWallet is the second consumer (`plugins/DWallet/docs/35-transaction-protocol.md`).

```text
p2p::mailbox::send_frame(recipient, "dmarket-order", type, id, payload_json)
// inbound: the guest's p2p.inbound handler gets {type, app, msg_type, id, sender, payload}
```

Properties (`crates/dlabs-p2p` + the kernel mailbox queue, opaque courier):

- direct dial when online, store-and-forward relay when offline (delivered automatically by periodic tick);
- idempotent by `(app,id)`: direct+relay duplicates are dropped;
- delivery receipt: event `delivered`, topic `mailbox:{app}:{id}`;
- absent from DChat history (`/crdt/messages`);
- size/TTL/quota caps match the chat relay; the relay never learns `app`/`payload`.

## Order state machine

```mermaid
stateDiagram-v2
    [*] --> Submitted
    Submitted --> Accepted: seller accepts + payment instructions
    Submitted --> Approved: free offer (amount 0), no accept or payment
    Submitted --> Rejected: seller rejects
    Submitted --> Cancelled: buyer cancels
    Accepted --> PaymentReported: buyer reports the transfer
    Accepted --> Expired: payment deadline
    PaymentReported --> Approved: seller verifies the total
    PaymentReported --> PaymentProblem: underpaid or proof issue
    PaymentProblem --> PaymentReported: buyer corrects
    Approved --> Delivered: LicenseBundle received
```

`Approved` MUST be idempotent: one order never yields two license issues (`transition_allowed` + the status row).

Rules the implementation enforces:

1. **Free offers skip payment.** A submitted order may be approved only when the signed offer it cites is free and still on sale; the store issues through the same approval path, and the buyer gets the bundle without `OrderAccepted` or `PaymentReported`.
2. **Payment channels come from the signed offer.** `POST /orders/:id/report-payment` refuses a channel the offer does not list (checked before the buyer key is unlocked), and the offered channel is public in `VendorOffer`.
3. **Status frames are sender-checked.** `order-status` may only move an order to `cancelled`, `rejected`, `payment_problem` or `expired`, and only from the order's counterparty (`sent_by_counterparty(sender)`); it can never move an order to `approved`. Approval is local to the seller's own record.
4. **One offer version per sale.** The buyer may pin the version it saw with `offer_hash`; an offer republished since then is a different sale and the order is refused.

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

`buyer_reply_address` exists because the seller signer key differs from the transport key and the buyer may not be in ContactStore. `accepted_terms_hash` MUST equal the ProductDefinition/offer.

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

LicenseBundle is sent as the next message/attachment. Transfer proof never enters the License Forest.

## End-to-end flow

```mermaid
sequenceDiagram
    participant B as Buyer
    participant V as Admin/Reseller
    participant M as P2P Mailbox/Relay
    participant L as License Forest

    B->>B: Pick signed offer + current node pubkey
    B->>M: OrderRequest encrypted
    M->>V: Deliver (direct/relay)
    V->>M: OrderAccepted + payment instructions
    M->>B: Deliver
    Note over B,V: Manual money transfer outside the system
    B->>M: PaymentReported (+ optional proof blob)
    M->>V: Deliver
    V->>V: Verify transfer manually
    V->>L: Append signed issue event
    V->>M: OrderApproved + LicenseBundle
    M->>B: Auto-import + verify
    B->>M: Delivery receipt
```

## Operator local data

Admin/reseller keep a local-only order DB (wire objects + signatures, status, payment notes/proof, approval→event mapping, audit log, delivery status). Not a CRDT; backup is the operator's responsibility.

## Refund

Manual only: record a local payment note, issue `revoke` with reason `refund`, send status to the buyer. Reseller quota is not returned.

## Terminal state is decided by the vertical

**In code:** core `App\Commerce\Order\*` (`OrderService`, `OrderMessenger`, `OrderRecords`, per-vertical `OrderStateMachine`, `OrderVertical`); license end `App\Plugins\DMarket\Order\LicenseOrderInbox`. `dmarket_orders.vertical` (default `license`) selects the transition map; a `marketplace` order has no transition to `approved` (structural). Signing goes through `App\Commerce\SigningKey`. Counterparty is `dmarket_orders.counterparty_endpoint_id`. `fulfillment_json` holds the marketplace tail.

States are shared, objects are not: `OrderRequest`/`OrderAccepted` carry license-only fields (`offer_hash`, `requested_kind`, `requested_term_days`, `accepted_terms_hash`, `signer_endpoint_binding_hash`), so the marketplace uses `App\Plugins\DMarketGoods\Order\ListingOrderRequest`/`ListingOrderAccepted`. Shared: `PaymentReported`, `OrderMessenger`, `OrderRecords`, `dmarket_orders`, `OrderStateMachine`, transport, idempotency, and the first three steps (`Request → Accepted → PaymentReported`). Ends differ:

| | License vertical | Marketplace vertical |
|---|---|---|
| Step after payment | `Approved` | `Shipped → Received \| Disputed` |
| Object issued | `IssuerEvent` + `LicenseBundle` | Two-signature `TradeReceipt` |
| Effect | Entitlement active, `ctx.license` opens | Both parties' reputation updated |
| Extra private data | Payment proof | Payment proof **+ recipient address/PII** |

Binding rules after the split:

- A new vertical gets its own end service, not an `if` branch in the entitlement-issuing flow.
- The receiver decides the vertical (`ingestIncomingRequest($payload, $vertical)`), never message content (else a sender could open the `approved` path).

Goods state machine, PII handling, disputes: [`52-marketplace/10-fulfillment-and-disputes.md`](52-marketplace/10-fulfillment-and-disputes.md). Roadmap: [`70-next-steps.md`](70-next-steps.md).
