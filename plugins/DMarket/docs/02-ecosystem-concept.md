# DMarket as a P2P Ecosystem — Concept, Verticals, Limits

Read first: DMarket is a P2P trade platform carrying licenses and physical goods; this decides which docs apply.

## 1. One kernel, two verticals

Two transaction classes share a foundation but **end differently**:

| | **License** vertical | **Marketplace** vertical |
|---|---|---|
| Sold | DLabsOS core, plugin, widget licenses | Physical goods between peers (e.g. broom, clothes, food) |
| Who may sell | Cert holders chained to the DLabs root (operational signer/reseller) | **Anyone**; listing self-signed with endpoint identity |
| Final object | `IssuerEvent` + `LicenseBundle` → entitlement | Hand-over proof signed by both parties |
| Guarantor | Cryptographic chain to root | **Nobody** — reputation + seller responsibility |
| Docs | `docs/00-reference/60-licensing/` (core) | [`52-marketplace/`](52-marketplace/README.md) |

Shared (commerce kernel, docs at this cluster's root): peer identity and trust chain (`docs/00-reference/60-licensing/10-trust-chain.md`, core), catalog & discovery ([`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md)), order protocol ([`35-order-protocol.md`](35-order-protocol.md)), reputation ([`38-reputation-and-trust-graph.md`](38-reputation-and-trust-graph.md)), key protection (same trust-chain doc), invariants ([`05-cross-vertical-invariants.md`](05-cross-vertical-invariants.md)).

```mermaid
flowchart TB
    subgraph K["Commerce kernel (shared)"]
        Id["Peer identity<br/>iroh endpoint key"]
        Cat["Catalog + discovery<br/>P2P feed & search"]
        Ord["Order protocol<br/>encrypted mailbox"]
        Rep["Reputation<br/>local web of trust"]
    end
    subgraph L["License vertical"]
        Root["DLabs Root M-of-N"] --> Cert["Operational/Reseller cert"]
        Cert --> Ent["Entitlement + ctx.license"]
    end
    subgraph M["Marketplace vertical"]
        Listing["Self-signed listing"] --> Ful["Hand-over + dispute"]
    end
    K --> L
    K --> M
    Root -. "paid cert" .-> Badge["Verified seller badge"]
    Badge -. "shown on" .-> Listing
```

## 2. Who may sell

Marketplace listings are self-signed and permissionless: signed with the seller's endpoint identity, no DLabs cert or approval. A DLabs cert requirement would make DLabs the de facto gate, unscalable and legally liable for approvals. Consequence: fake and free listings are possible; handling is receiver-side ([`52-marketplace/00-listing-and-seller.md`](52-marketplace/00-listing-and-seller.md), [`38-reputation-and-trust-graph.md`](38-reputation-and-trust-graph.md)).

## 3. DLabs revenue model

Through the existing license chain, no new payment mechanism: (1) DLabs product licenses (`docs/00-reference/60-licensing/`); (2) paid seller verified badge, a time-limited cert via the same ceremony ([`52-marketplace/20-verified-badge.md`](52-marketplace/20-verified-badge.md)). No transaction commission: DLabs is not in the transaction path.

## 4. Responsibility limits (MUST)

- DLabs is not a marketplace operator or intermediary and provides no escrow.
- DLabs does not guarantee goods exist, ship, or match the description, and does not mediate disputes; the system only records signed claims.
- The verified badge states seller identity was checked; FORBIDDEN to display it as a guarantee of goods, shipping, or refund.
- Tax, permit, and legality duties lie with the seller. The system is FORBIDDEN to be designed, named, or marketed as a way to avoid reporting.
- No filter on regulated/prohibited goods; absence of a filter is not approval.

## 5. P2P search nature

1. **Never complete:** only sellers reachable via known/connected peers; no global index.
2. **Never neutral:** listings are free, so ordering rests on trust/social closeness, or the biggest producer dominates.

Positioning: an expanding circle-of-acquaintances marketplace. UI is FORBIDDEN to present results as a complete list of offers. Mechanism: [`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md).
