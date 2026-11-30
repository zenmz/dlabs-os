# DMarket — P2P Trade Ecosystem: Index

Entry point for the DMarket docs: a commerce kernel plus two verticals (digital licenses, physical goods). Read the cluster map to pick the doc for your task, and [Decisions](#decisions) for the locked rules.

The license engine (trust chain, license chain, delivery, runtime gate) lives in core: `docs/00-reference/60-licensing/`, because every node carries the gate. This folder is the market.

- **Reused foundations** (read first when touching transport): community CA + relay + P2P sync patterns in `docs/00-reference/50-workspace/70-p2p/`, and the generic fabric `docs/10-planning/30-p2p-mesh-fabric.md`.
- **Reuse limit:** raw `DocStore`/`ctx.p2p.doc()` is FORBIDDEN as an authoritative ledger/catalog (persist-before-validation). Use validated stores (`LicenseStore`/`MarketStore`); iroh gossip, ALPN, relay, identity, and `NeighborUp` catch-up are still reused.

## Cluster map

**Commerce kernel** (shared by both verticals):

| File | Covers |
|---|---|
| [`00-overview.md`](00-overview.md) | Positioning, roles/modes, component map, scope. |
| [`02-ecosystem-concept.md`](02-ecosystem-concept.md) | **Start here.** Two verticals, who may sell, revenue model, responsibility limits, P2P search nature. |
| [`05-cross-vertical-invariants.md`](05-cross-vertical-invariants.md) | MUST/FORBIDDEN invariants: trust, ledger, key, privacy. |
| [`15-threat-model.md`](15-threat-model.md) | Threats and mitigations (marketplace spam/sybil, address leak, fraud). |
| [`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md) | Signed catalog, global vs per-seller feed, P2P search fan-out. |
| [`35-order-protocol.md`](35-order-protocol.md) | Encrypted mailbox, order wire schema, order → approve → deliver flow. |
| [`38-reputation-and-trust-graph.md`](38-reputation-and-trust-graph.md) | `TradeReceipt`, local trust-weighted score, anti-sybil. |
| [`40-package-delivery.md`](40-package-delivery.md) | `Catalog/` + `Package/` modules, artifact byte path, "buyer pulls, seller never pushes". |
| [`50-reseller-and-influencer.md`](50-reseller-and-influencer.md) | Reseller and influencer partnerships with any store or DLabs: settlement modes, negotiation, dynamic quota (planned, workplan S4.16). |
| [`45-publisher-submission.md`](45-publisher-submission.md) | Publisher → signer review: zip storage, mailbox hop, status replies. |
| [`46-operator-package-consolidation.md`](46-operator-package-consolidation.md) | Target package set: seller engine in DMarket, Ops, Governance, Goods. |
| [`47-store-identity-trust-tiers-and-submission.md`](47-store-identity-trust-tiers-and-submission.md) | Signed `StoreProfile`, three trust tiers, community trust guard. |
| [`48-seller-abilities-and-payment-profile.md`](48-seller-abilities-and-payment-profile.md) | Seller engine abilities, My store, payment profile (plan). |
| [`49-store-telemetry-and-error-traces.md`](49-store-telemetry-and-error-traces.md) | Install reports, sanitized error bursts, buyer ratings. |
| [`55-policy-and-operations.md`](55-policy-and-operations.md) | Terms, reseller agreement, refund/privacy/accounting, seller responsibility. |
| [`60-operational-gates.md`](60-operational-gates.md) | Defaults, gates, residual risks. |
| [`70-next-steps.md`](70-next-steps.md) | What remains, by wave, with exit criteria. |
| [`90-e2e-harness.md`](90-e2e-harness.md) | Multi-host Docker E2E on Rust nodes and what it proves. |

**Verticals:**

| Location | Covers | Status |
|---|---|---|
| `docs/00-reference/60-licensing/` (core) | License engine: forest, replication, reseller, lifecycle, delivery, runtime gate. | Mostly running |
| [`52-marketplace/`](52-marketplace/README.md) | Physical goods between peers: self-signed listing, fulfillment & disputes, verified badge. | Running except verified badge |

## Normative language

MUST/FORBIDDEN = invariant; Default v1 = parameter changeable by new policy version; Gate = work that must pass before the next phase.

## Decisions

Platform decisions live in core docs; these belong to the market.

**License vertical**

1. Core license is lifetime; plugin/widget is lifetime or subscription.
2. Device binding = P2P node pubkey (iroh identity).
3. Revocation and ledger spread via gossip + P2P catch-up; no central server.
4. Signing/encryption reuse existing primitives; Argon2id only for the key-wrapping KDF.
5. LicenseChain is a per-issuer, content-addressed hash-chain forest.
6. Root of trust is a cold M-of-N multisig; daily sales use the operational signer.
7. Package releases are signed by a key separate from the license issuer.
8. Every DMarket plugin is a protected system plugin (no license needed); only the storefront ships in core's built-in set, publisher administration is separate packages.
9. Payment is 100% manual and out of band; payment proof is local-only; refund is manual + revoke ([`35-order-protocol.md`](35-order-protocol.md)).

**Marketplace vertical and market kernel** (rule — reason/rejected — doc)

| Rule | Reason / rejected | Doc |
|---|---|---|
| Issuer-cert issuance uses a two-phase queue in `DMarketOps` for all four cert types; validation in `Issuance\CertFieldSpec`; submission via `SigningRequestQueue`. | Replaces atomic one-submit registration. Internal HTTP between plugins rejected (CSRF/`Sec-Fetch-Site`, loses transaction). | `plugins/DMarketOps/README.md` |
| Terms are versioned by hash: `ProductDefinition` → `OrderRequest` → `LicensePayload`; reseller-agreement hash sits in the cert. | Consent must be provable against a text version. | [`55`](55-policy-and-operations.md) |
| Order transport = generic encrypted P2P mailbox. | DocStore broadcast rejected (orders not public); JSON over DChat rejected (mixes domain messages into chat history). | [`35`](35-order-protocol.md) |
| `ProductDefinition` signed by operational signer; `VendorOffer` signed by seller with expiry; price is not an entitlement. Certs/bindings/governance events are public objects; offers without cert are quarantined; buyer verifies offer → root before ordering. | — | [`32`](32-market-catalog-and-discovery.md) |
| Operator functions are single-function plugins (list in [`../README.md`](../README.md)); no aggregator dashboard. | Separate window and dock beats a mode pill swapping the screen; signer pill duplicated (~56 lines) instead of coupling via a core layer. | [`00`](00-overview.md) |
| Two verticals over one commerce kernel. | Not "the DLabs license shop" anymore. | [`02`](02-ecosystem-concept.md) |
| Listings are self-signed and permissionless (seller's merchant key). | "DLabs cert required" rejected: DLabs becomes de facto gate and liable for approvals. Filtering moves to the receiver. | [`52-marketplace/00`](52-marketplace/00-listing-and-seller.md) |
| Goods trust = signed reputation + web of trust, score computed locally, weighted by social distance. | Global score rejected (needs central authority, manipulation target); third-party escrow rejected (intermediary + custody of funds). | [`38`](38-reputation-and-trust-graph.md) |
| Search results are never complete or neutral; ranking MUST be trust-weighted; UI MUST NOT present them as a full offer list. | Reach limited to acquaintances; without trust weight the biggest producer dominates. | [`02`](02-ecosystem-concept.md), [`32`](32-market-catalog-and-discovery.md) |
| DLabs is not a marketplace operator: no escrow, arbitration, or commission; tax/permit duties lie with the seller. | DLabs is outside the transaction path; MUST NOT be designed/marketed to avoid reporting. | [`02`](02-ecosystem-concept.md), [`55`](55-policy-and-operations.md) |
| First three order steps shared (`Request → Accepted → PaymentReported`); `OrderService::approve()` split per vertical. | Goods branch inside the entitlement-issuing flow rejected. | [`35`](35-order-protocol.md), [`52-marketplace/10`](52-marketplace/10-fulfillment-and-disputes.md) |
| Goods PII only via encrypted mailbox after `Accepted`, on explicit buyer action; only `contact_hash` sits in the signed object. | Automatic sending lets the seller's action trigger disclosure; buyer cannot back out after seeing final price+shipping. | [`05`](05-cross-vertical-invariants.md), [`52-marketplace/10`](52-marketplace/10-fulfillment-and-disputes.md) §3 |
| Reputation (anti-sybil cap, two-signature veto, receipt propagation, soft ranking multiplier), search (reverse-path, ephemeral results, `online_peers` priority), goods PII retention and dispute limits, own wire objects, badge, per-seller feeds. | Reasons live in the owning docs. | [`38`](38-reputation-and-trust-graph.md), [`32`](32-market-catalog-and-discovery.md), [`52-marketplace/10`](52-marketplace/10-fulfillment-and-disputes.md), [`52-marketplace/20`](52-marketplace/20-verified-badge.md) |
| Goods vertical is a separate package and window (`DMarketGoods`); mandatory document sentences are sent by the server as data. | Guarantees differ (chained cert vs self-signed, disputes recorded not decided); one window implies equal guarantees. Self-signed goods MUST NOT carry a marker resembling the verified badge. | `plugins/DMarketGoods/README.md` |
| Buyer side (`LicenseOrderInbox` + `VaultPayloads`, package `DMarket`) and issuer side (`LicenseOrderApproval` + `Issuance/*`, package `DMarketIssuance`) are split; core provides `NoPayloadVault` as default `PayloadVault`. | Buyer-shipped App Store must not require an issuance engine. Empty vault leans SAFE: a license looks expired early, never alive longer. | `docs/00-reference/60-licensing/README.md` |

### Defaults v1 (market)

| Parameter | Default |
|---|---|
| Reseller base quota | Set per cert; no global business default. |
| Order mailbox TTL | 30 days; license delivery 90 days. |
| Offer validity | Max 30 days before a new offer must be published. |

### Accepted residual risks

- Payment disputes/chargebacks outside the protocol — no escrow or arbitration.
- Relay metadata still reveals sender, recipient, time, and approximate size.
- P2P search is never complete and never neutral.
