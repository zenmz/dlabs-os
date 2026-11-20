# Listing & Seller Identity

Self-signed `Listing`, merchant key, per-seller feeds, receiver-side spam control. Kernel: [`../32-market-catalog-and-discovery.md`](../32-market-catalog-and-discovery.md).

## 1. Seller identity = local merchant key

Listings are not signed by the iroh endpoint key (private key lives only in the Rust daemon; no arbitrary-sign API, see [`15-threat-model.md`](../15-threat-model.md)). Sellers register with nobody: identity is a local merchant key (KeyVault role `merchant`, Argon2id machine-bound envelope).

`seller_endpoint_id` in a listing is a claim, proven operationally (a fake endpoint never receives orders).

- Losing the merchant key = losing identity and reputation. Keys can be backed up; no `migrate` path, since no authority may move reputation.
- One merchant key may be used from different endpoints; history follows.
- Display name is not identity (mutable, non-unique, MUST NOT drive decisions); only `seller_signer_pubkey` is unique. It is separate from DChat `p2p_nickname`.

## 2. `Listing` object

**Code:** `App\Plugins\DMarketGoods\Listing\Listing` + `ListingVerifier`/`ListingWireCodec`/`ListingTopic`/`ListingPublishService`; store `App\Plugins\DMarketGoods\Store\*` (`ListingIngestPipeline`/`ListingStore`/`MerchantSubscriptions`); listener `App\Listeners\ListingFeedIngestListener`; tables `dmarket_listings` + `dmarket_merchant_follows`; CLI `listing:publish`/`listing:retire`/`listing:list`/`merchant:follow`. Results use `App\Commerce\VerifyResult`. `stock_hint` is part of the object; `listing_version` must be ≥ 1.

Self-signed, content-addressed, append-only like `ProductDefinition`/`VendorOffer`, but no `publisher_cert_id`:

```text
Listing {
  schema_version,
  network_id,
  object_type: "listing",
  listing_id,
  seller_signer_pubkey,                     // merchant key — seller identity
  seller_endpoint_id,                       // CLAIM of contact address, proven operationally
  title,
  description,
  category,
  price { amount, currency },
  shipping { regions: [...], cost_note },   // final shipping negotiated in the order
  media: [ { blob_sha256, size, mime } ],   // photos: hash only, bytes via P2P blob
  stock_hint: "available" | "limited" | "out",
  status: "active" | "retired",
  listing_version,
  published_at,
  signature,                                 // by seller_signer_pubkey
}
```

- Verification = signature matches `seller_signer_pubkey`; no cert chain. Valid means "this peer published this", not "this is true".
- `media` holds hashes; bytes come via P2P blob (`POST /blobs/pull`); mismatching bytes MUST NOT be shown.
- Price/stock change = new `Listing` with higher `listing_version`. No delete; stop selling = signed `status: "retired"`.
- Price is indicative; the binding figure is in `Accepted` ([`10-fulfillment-and-disputes.md`](10-fulfillment-and-disputes.md)).

## 3. Per-seller feed, not a global feed

The marketplace MUST NOT copy the global license feed (reason: [`../32-market-catalog-and-discovery.md`](../32-market-catalog-and-discovery.md)).

```text
seller topic = sha256("dlabsos-dmarket-seller-v1:" || network_id || seller_endpoint_id)
```

- Subscribe to sellers you follow or saved from search; unfollow = unsubscribe, old objects may be evicted locally.
- New sellers: fan-out query ([`../32-market-catalog-and-discovery.md`](../32-market-catalog-and-discovery.md)).

## 4. Spam control is on the RECEIVER

Publish-point filtering is impossible; only what your node stores and shows is controllable:

- Objects from unfollowed sellers never enter the store; answers to your own queries go to the ephemeral, quota-limited `dmarket_search_results` and move only on follow.
- Results rank by trust-graph weight ([`../38-reputation-and-trust-graph.md`](../38-reputation-and-trust-graph.md)); unknown sellers cannot drown known ones.
- Blocking per `endpoint_id` is local and lasts until removed.
- Per-seller per-period limits (listing count, media size) apply at ingest; over-limit objects are not stored.

## 5. Forbidden

- Storing listings from unknown peers without an explicit request.
- Showing listings with a failing signature (fail-closed) or photos whose hash mismatches `media[].blob_sha256`.
- Marking self-signed sellers with a cue resembling the verified badge ([`20-verified-badge.md`](20-verified-badge.md)).
- Putting address, phone, or buyer identity in a `Listing` (public object); PII goes only via mailbox.
