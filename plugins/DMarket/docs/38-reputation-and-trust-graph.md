# Reputation & Trust Graph — Replacing Escrow Without an Intermediary

Trade receipts and locally computed reputation. Read before touching `App\Plugins\DMarketGoods\Reputation\*` or showing scores in UI. The license vertical does not depend on it (cert chain: `docs/00-reference/60-licensing/10-trust-chain.md`).

**Code:** `App\Plugins\DMarketGoods\Reputation\*` (`TradeReceipt`, `TradeReceiptVerifier`, `ReputationService`, `ReputationScorer`, `ReputationScore`, `ReputationLimits`, `ReputationWireCodec`, `ReputationTopic`) + `Store\ReputationStore`/`ReputationIngestPipeline` + table `dmarket_trade_receipts` + CLI `market:receipt:*`/`market:reputation`.

## Problem

Escrow and arbitration vanish without an intermediary, and a signature does not prove goods shipped. What can be built is a reputation cost for defaulters, valid only if testimony cannot be forged or bulk-bought.

## `TradeReceipt`

Signed, content-addressed (pattern of [`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md)):

```text
TradeReceipt {
  schema_version,
  network_id,
  object_type: "trade-receipt",
  receipt_id,
  order_ref_hash,          // binds to the order without leaking its content
  counterparty_endpoint_id,
  role: "buyer" | "seller",
  outcome: "completed" | "disputed" | "cancelled",
  rating: 1..5 | null,
  note_hash: sha256 | null,  // free-text note is NOT broadcast, only its hash
  completed_at,
  signature_by_self,
  signature_by_counterparty | null,
}
```

- Two signatures = both acknowledge; only these count fully. One signature = unilateral claim, stored and shown as a claim, weight ~0.
- `order_ref_hash` MUST reference a real order ([`35-order-protocol.md`](35-order-protocol.md)); otherwise colluders mint receipts without trading.
- Free-text notes MUST NOT be broadcast; only the hash. Text goes via mailbox ([`05-cross-vertical-invariants.md`](05-cross-vertical-invariants.md)).

## Score is LOCAL, never global

Each node computes its own score from testimony it holds, weighted by the witness's social distance:

```text
score(seller) = Σ weight(witness) × value(receipt)
weight(witness) = f(trust-graph distance from ME to the witness)
  distance 1 (my trusted contact)         → full weight
  distance 2 (trusted by my contact)      → sharply lower
  distance ≥3 or unconnected              → ~0
```

A global score needs a central computer and is a manipulation target. Two people may see different numbers; UI MUST label it "according to your network". Trust-graph inputs come from the kernel: `docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md`.

## Anti-sybil

- Identities outside your trust graph weigh ~0.
- Total cap on strangers: the sum of ALL strangers never exceeds `ReputationLimits::STRANGER_TOTAL_CAP` (default 0.5), since 1,000 × 0.05 = 20× a trusted contact. Tested with 1,000 colluding identities.
- Receipts must pair with a real order, so an attack costs a full order flow.
- The verified badge ([`52-marketplace/20-verified-badge.md`](52-marketplace/20-verified-badge.md)) is a second, money-priced path.

## Known abuse (stated openly)

| Attack | Effect | Mitigation (not a solution) |
|---|---|---|
| Collusion ring | Accounts give each other good receipts | Social-distance weight: a ring unconnected to the victim's graph has no effect |
| Review extortion | Buyer threatens `disputed` to pressure seller | Unilateral receipts weigh ~0; `disputed` needs an order trail |
| Reputation burn | Competitor buys many small trades then disputes | Per-witness weight capped; repeated receipts from one counterparty saturate |
| Cold start | New sellers struggle to begin | Paid badge and direct-contact guarantee as alternative entry |
| Reputation sold | Good account is transferred | Undetectable; accepted risk, as in any marketplace |

## Limits — MUST be stated in UI

- Reputation is not a guarantee; the party paying first bears full risk. High score = "good testimony from people your network trusts", not "safe".
- No score is not a bad sign; UI MUST NOT render it as a warning.
- The system does not cancel, hold funds, or rule on disputes ([`52-marketplace/10-fulfillment-and-disputes.md`](52-marketplace/10-fulfillment-and-disputes.md)).

## Defaults and open points

- **Receipt propagation:** the witness publishes to their own feed (rated party does not curate itself); the rated party publishes the two-signature version to theirs. Content-addressing dedupes; the per-seller feed is reused via a `kind`-tagged envelope.
- **Weights and saturation** (`ReputationLimits`, v1 defaults, not invariants): trusted 1.0 · contact 0.5 · followed seller 0.5 · stranger 0.05 (total cap 0.5) · saturation 0.25x after the 3rd testimony from the same witness. Change once real network data exists.
- **Open:** receipt expiry (does a 3-year-old trade count fully) — deliberately unlocked until there are users.

## Accepted limit: the rated party can refuse

A seller can refuse to countersign, so bad reputation forms slowly. A unilateral receipt stays stored and shown as a claim, reading "pending, unanswered" after `COUNTERSIGN_GRACE_SECS` (default 14 days). No score drops from it: lowering on unilateral claims opens cheaper slander.
