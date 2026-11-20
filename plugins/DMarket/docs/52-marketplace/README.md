# Marketplace Vertical — Peer-to-Peer Goods Trading — Index

Marketplace vertical index (physical goods). Read [`../02-ecosystem-concept.md`](../02-ecosystem-concept.md) first.

**Running:** `App\Commerce\Order\*`, `App\Plugins\DMarketGoods\{Listing,Search,Order,Reputation}\*`, "Goods (P2P)" UI in plugin `DMarket`. **Not yet:** verified badge ([`../70-next-steps.md`](../70-next-steps.md)). Seller identity is a merchant key ([`00-listing-and-seller.md`](00-listing-and-seller.md) §1).

## Difference from the license vertical

Same kernel; three differences:

| | License | Marketplace |
|---|---|---|
| Listing authority | Cert chained to the DLabs root | **Self-signed** by the seller identity |
| Catalog distribution | One global feed | **Per-seller feed** + search fan-out |
| Transaction end | Cryptographic entitlement | Handover proof + reputation |

Unchanged: no PII/payment in broadcast, append-only, fail-closed.

## Reading order

| # | File | Summary |
|---|---|---|
| 1 | [`00-listing-and-seller.md`](00-listing-and-seller.md) | Self-signed `Listing`, seller identity, per-seller feed, receiver-side spam control. |
| 2 | [`10-fulfillment-and-disputes.md`](10-fulfillment-and-disputes.md) | Physical-goods state machine, address/PII, tracking, handover, disputes. |
| 3 | [`20-verified-badge.md`](20-verified-badge.md) | Paid seller badge: time-limited cert, what it means and does not. |

Reputation: [`../38-reputation-and-trust-graph.md`](../38-reputation-and-trust-graph.md).
