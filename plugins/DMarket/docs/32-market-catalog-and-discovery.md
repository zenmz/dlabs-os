# MarketStore, Catalog, Offer, and Discovery Bootstrap

Public signed discovery data: catalog, vendor offers, bootstrap directory, per-seller feeds, P2P search. Private orders: [`35-order-protocol.md`](35-order-protocol.md).

**In code:** `ProductDefinition`/`VendorOffer`/`MarketStore` in `plugins/DMarket/src/catalog.rs`, publishing in `src/publish.rs` (`publish_product`, `publish_offer`, `publish_release`) behind `POST /seller/products|offers|releases`; `OrderService::submit()` (`src/order.rs`) resolves verified offers. Verification is `crates/dlabs-licensing` (`CertResolver`, `Canonical`) through the guest `licensing` capability. Open items: `docs/00-reference/60-licensing/README.md` (core).

Raw `DocStore` is unfit for an authoritative catalog (unrestricted delete, persist-before-validation); the catalog uses a validated, content-addressed `MarketStore` with signed retirement/supersession, not tombstones.

## ProductDefinition (signed product catalog)

Issued by the operational admin:

```text
ProductDefinition {
  product_id: "dlabsos-core" | "plugin:{slug}" | "widget:{slug}",
  display_name,
  description,
  available_kinds,
  allowed_terms_days,
  compatibility: { min_kernel, max_kernel | null },
  terms_version,
  terms_hash,
  status: "active" | "retired",
  catalog_version,
  published_at,
  publisher_cert_id,
  category | null,
  tagline | null,
  icon | null,
  bundle_items | null,
  screenshots | null,
  assets: [{ role: "icon"|"banner"|"screenshot", blob_id: sha256, mime }] | null,
  signature,
}
```

Optional fields are hashed only when present, so a product published without them keeps its hash. `assets` are image blobs the store pins; a buyer without the package pulls them from the seller by `blob_id` (`GET /plugins/:slug/assets/:filename?blob_id=`). The route serves only allowlisted image types with `Content-Security-Policy: sandbox`, because the bytes come from peers.

Topic:

```text
sha256("dlabsos-dmarket-catalog-v1:" || network_id)
```

Content-addressed `MarketStore` objects:

```text
product:{product_id}:{catalog_version} = signed definition
offer:{offer_hash}                     = signed vendor offer
```

Objects are verified before persist. Products/offers are never deleted; retire/expire/supersede is a new signed object/state. A `retired` product cannot be newly sold, but old lifetime licenses stay verifiable.

### Cert resolution for pre-purchase verification

Objects reference `publisher_cert_id` / `seller_cert_id` / `signer_endpoint_binding_hash` without embedding the cert. Operational cert, `ResellerCert`, `SignerEndpointBinding`, and governance events are public objects replicated via the LicenseStore/governance forest (`docs/00-reference/60-licensing/20-license-chain.md`; keys `cert:{cert_hash}`, `authority:{event_hash}`). A buyer caught up on catalog + license forest verifies offer → cert → RootPolicy **before** ordering or accepting a LicenseBundle. An offer whose cert/binding has not arrived is quarantined ("not yet verified"), never shown as valid.

## Bootstrap and discovery for new installs

A new install has no contacts, so it needs a first peer. Default v1:

```text
BootstrapDirectory {
  network_id,
  version,
  endpoints: [{endpoint_id, encryption_pubkey, role_hint}],
  valid_until,
  publisher_cert_id,
  signature,
}
```

- The build carries a last-known signed directory with at least 3 endpoints (admin + bootstrap reseller/peer) at different operators/locations.
- New directories spread via MarketStore; accepted only if operational-signed with a higher version.
- A bootstrap peer is not a trust authority; it only gives the initial path.
- If all bootstraps are offline, import a vendor invite: `dmarket://invite/<base64url(offer + SignerEndpointBinding)>`.
- Existing licenses verify offline regardless; browse/update/revoke catch-up needs one reachable peer.
- A reseller may opt in as bootstrap peer with no extra cryptographic capability.

## Offer versions

For one `(seller_cert_id, offer_id)` only the version with the latest `valid_from` is on sale (`MarketStore::verified_offers`); ties go to the earlier `valid_until`, then the lower `offer_hash`, so every peer picks the same version from signed fields alone. A seller changes price or payment channels by publishing a new version with the same `offer_id`, and withdraws an offer by publishing a version that is already expired: the expired version still verifies and replicates, and it hides every older version. The verifier therefore refuses only a version that has not started yet, never an expired one, so a withdrawal still verifies on a peer that receives it late.

## VendorOffer

Published by the store (`seller_cert_id` is the operational cert the store holds; `endpoint_id`/`encryption_pubkey` come from this node unless the caller names another):

```text
VendorOffer {
  offer_id,
  seller_signer_pubkey,
  seller_cert_id,
  signer_endpoint_binding_hash,
  seller_endpoint_id,
  seller_encryption_pubkey,
  product_id,
  kind,
  term_days | null,
  currency: "IDR",
  amount_minor: u64,
  valid_from,
  valid_until,
  note,
  signature,
}
```

The catalog verifier checks the seller cert is still valid, the dual-signed endpoint binding is valid, product/kind/term scope matches, and the offer is not expired. **Price is not part of LicenseCert**; the offer hash goes into the order as proof of what the buyer chose.

Payment instructions are not broadcast; they go privately in `OrderAccepted` or a shared contact profile.

---

# Two catalog distribution models

Above is the global feed model (license vertical); it MUST NOT be copied as-is for the marketplace.

| | License vertical | Marketplace vertical |
|---|---|---|
| Distribution | **One global feed** `sha256("dlabsos-dmarket-catalog-v1:"‖network_id)` | **One feed per seller** `sha256("dlabsos-dmarket-seller-v1:"‖network_id‖seller_endpoint_id)` |
| Subscribers | All nodes | Only those following that seller |
| Discovery | Bootstrap directory + catalog spreads itself | **Query fan-out** to connected peers |
| Object authority | Root-signed `publisher_cert_id` | Seller identity self-signed |

Why per-seller feeds: a global marketplace feed makes every node store and gossip every listing worldwide (cost grows with listings, and one aggressive publisher loads the network). You store what you chose to follow.

## Search fan-out (finding unfollowed sellers)

```text
buyer ──query(keywords, category)──► connected peer (bounded)
                                      │
       ◄──answer: signed Listing ─────┘  (per-answer quota)
                                      │
                                      └─► peer forwards to its contacts
                                          (small TTL, e.g. 2 hops)
```

**In code:** `App\Plugins\DMarketGoods\Search\*` (`SearchService`/`SearchQuery`/`SearchAnswer`/`SearchWireCodec`/`SearchTopic`/`SearchLimits`/`ListingMatcher`/`SearchRanker`), tables `dmarket_search_queries` + `dmarket_search_results`, listener `App\Listeners\ListingSearchMailboxListener`, CLI `listing:search`/`listing:search:results`.

Reused kernel pieces: presence directory (candidates; a heartbeat is not proof of connection, `docs/10-planning/45-p2p-global-directory-sync.md` §1), `online_peers` (prioritized targets, limit 3), encrypted mailbox (query + answer), P2P blob (photo bytes by hash).

Rules binding the implementation:

- Queries MUST have a small TTL and bounded fan-out (else amplification).
- Unrequested answers are FORBIDDEN to store: only answers to queries this node issued/forwarded, within their window, with a quota (limit 2).
- Order by trust-graph weight ([`38-reputation-and-trust-graph.md`](38-reputation-and-trust-graph.md)), not text relevance.
- Keywords leak to every peer passed; UI is FORBIDDEN to promise private search.
- Results are never complete and MUST be shown so ([`02-ecosystem-concept.md`](02-ecosystem-concept.md) §5).

Listing object and seller rules: [`52-marketplace/00-listing-and-seller.md`](52-marketplace/00-listing-and-seller.md).

## Three limits enforced by the implementation

**1. Answers return reverse-path, not directly.** Kernel `send_mailbox` (`daemons/p2p/src/mailbox.rs`) refuses endpoints without an `enc_pubkey` in the contact store, and a far peer may not know the requester. A→B→C: C answers B, B forwards to A:

```text
A ──query(ttl 2)──► B ──query(ttl 1, reply_to=B)──► C
A ◄──answer(hop 1)── B ◄──answer(hop 0)──────────── C
```

A relay can hide results but cannot fabricate: each self-signed `Listing` is re-verified at every hop. The requester's endpoint stays hidden from far peers.

**2. Search results do NOT enter the listing store.** Results land in ephemeral `dmarket_search_results`, not `dmarket_listings`: the listing store means "sellers I chose to follow", the receiver's only flood control ([`52-marketplace/00-listing-and-seller.md`](52-marketplace/00-listing-and-seller.md) §4). A result moves on `merchant:follow` through the same ingest pipeline; no second entry path.

**3. `online_peers` is a priority, not a requirement.** Strict filtering made search a silent no-op: `online_peers` derives from gossip topic membership, so a node with no feed subscription reads it empty. Targets are known contacts, online first then trusted, cut at `MAX_FANOUT`. A dead peer costs nothing; late answers are rejected by the query-window gate.
