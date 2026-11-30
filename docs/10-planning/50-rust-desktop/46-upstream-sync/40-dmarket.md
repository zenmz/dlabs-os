# Upstream sync: DMarket App Store (S4)

Port the DMarket App Store work: signed storefront assets and payment channels, publisher submission, P2P discovery and catch-up, offer versions, free offers, sender-checked order frames, the redesigned UI, the E2E harness and the plan docs. Rules, ranges and priority: [README](README.md).

### S4.1 Catalog schema and signed storefront model (assets, payment channels, bundle metadata)
- **Status:** done. `0002_storefront_meta_assets_payment_channels.sql`, `src/storefront.rs` (`normalize_channels`, `normalize_assets`, `mime_for_filename`, `is_canonical`), optional hashed fields on both structs, verifier rejects non-canonical lists, and `/catalog` returns them through the database round trip. Tests: `dmarket_parity_test.rs` (6 new), `dmarket_plugin_test.rs::test_catalog_exposes_the_signed_payment_channels`
- **Was:** `server/migrations` had only `0001_baseline.sql`, and `ProductDefinition`/`VendorOffer` in `plugins/DMarket/src/catalog.rs:30-217` had no optional fields.
- **Upstream:** 32249bb, 29ec5cf: `Catalog/{ProductDefinition,VendorOffer,PaymentChannels,StorefrontAssets,CatalogVerifier}.php`, `Catalog/Models/Stored*.php`, migrations `2026_11_26_000001_add_storefront_meta…`, `2026_11_26_000003_add_assets_and_payment_channels…`.
- **Rust target:** new `plugins/DMarket/server/migrations/0002_storefront_meta_assets_payment_channels.sql`; `src/catalog.rs` (structs, `payload`, `from_array`, `save_product`/`save_offer`, `product_from_row`/`offer_from_row`, `PRODUCT_COLUMNS`/`OFFER_COLUMNS`); new `src/storefront.rs` (`PaymentChannels`, `StorefrontAssets`).
- **Change:**
  - Migration: `ALTER TABLE dmarket_catalog_products ADD COLUMN category TEXT; tagline TEXT; icon TEXT; bundle_items TEXT; screenshots TEXT; assets TEXT`. `ALTER TABLE dmarket_catalog_offers ADD COLUMN original_amount_minor INTEGER; payment_channels TEXT`. JSON columns are stored as TEXT.
  - `ProductDefinition` gets `category`, `tagline`, `icon: Option<String>`, `bundle_items`, `screenshots: Option<Vec<String>>` and `assets: Option<Vec<Value>>`. `payload()` adds each key **only when `Some`**, so v1 objects keep their hash.
  - `VendorOffer` gets `original_amount_minor: Option<i64>` and `payment_channels: Option<Vec<Value>>`, also hashed only when present.
  - `PaymentChannels::normalize`:
    - `KINDS = bank_transfer|qris|ovo|gopay`, at most 8 channels, and the list must not be empty.
    - Canonical keys in this order: `kind, label, account_name, account_number, qris_blob_id, note`. Nulls are kept and strings are trimmed; an empty string becomes null.
    - Length limits: label 64, account_number 64, account_name 128, note 255.
    - `qris` needs a lowercase sha256 `qris_blob_id`. Every other kind needs `account_number`.
    - `kind:lowercase(label)` must be unique.
  - `PaymentChannels::find_by_kind(channels, kind, label)`.
  - `StorefrontAssets::normalize`: 1-12 entries of `{role, blob_id, mime}`. Roles `icon|banner|screenshot`, blob_id is sha256 hex, mime is one of `image/png|jpeg|webp|svg+xml`. Also `MAX_BYTES = 4 MiB` and `mime_for_filename`.
  - `CatalogVerifier::verify_product`: return invalid `"ProductDefinition assets are malformed."` unless `Canonical(normalize(assets)) == Canonical(assets)`.
  - `CatalogVerifier::verify_offer`: return invalid `"Offer payment_channels are malformed."` on the same canonical test. Reject rather than repair.
  - `GET /catalog`: `product.to_array()`/`offer.to_array()` now carry the new fields. No shape change otherwise.
- **Tests to port:**
  - `Tests/Feature/PaymentChannelsAndAssetsTest.php` → `plugins/DMarket/Tests/dmarket_parity_test.rs`:
    - normalize gives a fixed shape for all 4 kinds
    - malformed-channels data set
    - an offer without channels keeps its v1 hash
    - signed offer with channels verifies and round-trips through `CatalogWireCodec`
    - non-canonical channels are rejected
    - product assets must be canonical images
    - unknown roles and bad hashes are rejected
  - `test_catalog_exposes_the_signed_payment_channels` → `crates/dlabs-http/tests/dmarket_plugin_test.rs`.
- **Depends on:** -
- **Verify:** `cargo test --manifest-path plugins/DMarket/Cargo.toml --test dmarket_parity_test`. Rebuild the wasm (playbook command), then `cargo test -p dlabs-http --test dmarket_plugin_test`.

### S4.2 Blob host surface, storefront asset/QRIS/proof blobs, image routes, buyer key
- **Status:** done. `blob-put`/`blob-mime` and `keyvault.exists`/`generate` in both WIT copies with host and SDK wrappers; `P2pHandle::{blob_put_local,blob_mime}`; SDK `Request::multipart`; guest routes `/buyer-key` (GET/POST), `/orders/:orderId/payment-proof`, `/assets/:filename`, `/plugins/:slug/assets/:filename`; `pull-blob` guest job with a 120 s `kv` dedupe, QRIS/asset prefetch on a valid offer, and both kinds added to `pinned-blobs`; kernel route `/api/{plugins,widgets}/{slug}/public/images/{*path}` serves bundled images image-only. Tests: `dmarket_plugin_test` (three), `packages_test`, `p2p_node_test`, `keyvault_throttle_test`.
  - **Was:** no local blob put or mime call, `keyvault.wit` had only `unlock`, no guest asset routes and no multipart parser.
  - Guest routes are missing (`src/routes.rs:21-36`).
  - The SDK has no multipart parser.
- **Upstream:** 29ec5cf, 32249bb: `Support/{LocalBlob,BlobImage}.php`, `Jobs/PullBlobJob.php`, `CatalogIngestPipeline::prefetchBlobs`, `DMarketBuyerController::{asset,pluginAsset,uploadPaymentProof,buyerKeyStatus,createBuyerKey}`, `DMarketServiceProvider::storefrontBlobIds`, `public/images/*` (11 files, about 2 MB of jpg).
- **Rust target:**
  - `crates/dlabs-plugin-sdk/wit/dlabsos-plugin/{p2p,keyvault}.wit` and `src/capabilities/mod.rs`.
  - `crates/dlabs-plugin-host/src/capabilities/{mod,p2p,keyvault}.rs` and `permissions.rs`.
  - `crates/dlabs-p2p/src/boot.rs` (`P2pHandle::blob_put_local`, `blob_mime`).
  - `crates/dlabs-plugin-sdk/src/http.rs` (multipart helper).
  - `crates/dlabs-http/src/{router.rs,packages/mod.rs}` (generic public-image route).
  - `plugins/DMarket/src/{routes,catalog,delivery,lib}.rs`, new `src/blobs.rs`.
  - `plugins/DMarket/public/images/*` (copy new), `manifest.json`.
- **Change:**
  - New WIT calls:
    - `blob-put(bytes, mime) -> result<string>`: local store, writes the `.mime` sidecar, pins. Same rules as `LocalBlob::put`.
    - `blob-mime(hash) -> option<string>`.
    - `keyvault.exists(role) -> bool` and `keyvault.generate(role, passphrase) -> result<_, string>`, both on `dlabs_keyvault::hot_vault::{exists,generate}` and gated by `check_keyvault`.
  - `GET /buyer-key` → `{exists}`.
  - `POST /buyer-key {passphrase 14..512}` → 201 `{exists:true}`, or 409 `"This node already has a buyer key."`.
  - `POST /orders/:orderId/payment-proof` (multipart `proof`, png/jpeg/webp, ≤4 MiB):
    - 404 `"Order not found."` when there is no buyer row
    - 201 `{proof_blob_id}`
    - 502 on store error
  - `GET /assets/:filename`:
    - A 64-hex name goes to `BlobImage::respond(id, ?peer)`:
      - invalid id → 404
      - blob missing → queue a pull (when `peer` is given), 404 `"Image is being fetched from the peer; retry shortly."` with `Retry-After: 10`
      - non-image mime → 415
      - otherwise bytes with headers `Content-Type`, `Cache-Control: private, max-age=86400`, `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; sandbox`, `X-Content-Type-Options: nosniff`
    - A name matching `^[a-z0-9-]+\.(svg|png|jpg|jpeg|webp)$` → bundled image. Any other name → 404 `"Invalid asset filename."`.
  - `GET /plugins/:slug/assets/:filename?blob_id&peer`: installed package image, else blob fallback, else 404 `"Plugin asset not found."`.
  - Bundled images `[INFERENCE design]`: the guest cannot read its package dir (the files scopes are only data/projects/home). Add a platform route `GET /api/{plugins|widgets}/{slug}/public/images/{file}` using `serve_static_file(package_dir.join("public/images"))`, plus image-only extensions. The guest answers 302 to it.
  - `PullBlobJob` becomes guest job `pull-blob {peer, blob_id}`:
    - `has || pull`, then `pin`; return `Err` so the job retries (upstream: 4 tries, backoff 30/120/600 s).
    - `once()` dedupe uses a `kv` key `dmarket:blob-pull:{peer}:{blob}` with a 120 s TTL.
  - Prefetch in `CatalogIngestPipeline::ingest_offer` after a valid save: the offer's `qris_blob_id`s, plus the product `assets[].blob_id` only when `offer.seller_cert_id == product.publisher_cert_id`.
  - `pinned-blobs` extension (`delivery.rs:317`) adds valid product asset blob_ids, valid offer `qris_blob_id`s and the sha256 of sent pending/changes_requested submissions (S4.4).
  - Manifest: no new permission keys beyond S4.4/S4.5.
- **Tests to port:** `DMarketBuyerControllerTest.php` → `dmarket_plugin_test.rs`:
  - `payment_proof_upload_lands_in_the_blob_store_pinned`
  - `blob_asset_route_serves_only_sandboxed_images`
  - `a_pure_buyer_node_can_create_its_buyer_key_once`
  - `a_valid_offer_queues_its_qris_image_from_the_seller`
  - `AppStoreRedesignTest::test_plugin_owned_asset_and_p2p_blob_fallback…` (asset part)
- **Depends on:** S4.1
- **Verify:** `cargo test -p dlabs-plugin-host`, `cargo test -p dlabs-p2p blob_store`, `cargo test -p dlabs-http --test dmarket_plugin_test` (after the wasm rebuild).

### S4.3 Report payment with a signed payment channel; orders index `free`/`offer`
- **Status:** done. `PaymentReported.payment_channel` (signed only when present, in DMarket and `dlabs-commerce`), report-payment validates the channel against the offer before unlocking the key and checks a sha256 proof id, the seller queues `pull-blob` for the proof, and `/orders` adds `free` + `offer.{payment_channels,seller_endpoint_id}`. Tests: `dmarket_plugin_test` (two), `dmarket_parity_test`, `wire_objects_test`.
- **Upstream:** 29ec5cf, ee04d4d: `Order/PaymentReported.php`, `OrderService::reportPayment`, `DMarketBuyerController::{reportPayment,orders,offerChannelFor}`.
- **Rust target:** `plugins/DMarket/src/{order,routes}.rs`. Mirror the twin in `crates/dlabs-commerce/src/order/wire/payment_reported.rs`.
- **Change:**
  - `PaymentReported.payment_channel: Option<Value>` (`{kind, label}`), hashed only when present.
  - `POST /orders/:orderId/report-payment` takes optional `payment_channel{kind in KINDS, label ≤64}` and `proof_blob_id` matching `^[0-9a-f]{64}$`.
  - Look the channel up via the buyer row's `request_json.offer_hash` → stored offer `payment_channels` → `find_by_kind`. If it is missing, return 422 `"The chosen payment channel is not offered by the seller for this order."` **before** unlocking the key.
  - Seller-side `ingest_payment_reported`: when `proof_blob_id` is a string, queue `pull-blob` (counterparty, id).
  - `GET /orders`: each order gets `free` (whether `verified_offer_by_hash(request.offer_hash).amount_minor == 0`) and `offer: {payment_channels, seller_endpoint_id} | null`.
- **Tests to port:**
  - `DMarketBuyerControllerTest::{report_payment_signs_the_chosen_offer_channel, report_payment_rejects_a_channel_the_offer_does_not_list, orders_index_flags_an_order_for_a_free_offer}` → `dmarket_plugin_test.rs`.
  - `OrderWireObjectsTest` (channel hash stability) → `dmarket_parity_test.rs`.
- **Depends on:** S4.1, S4.2
- **Verify:** `cargo test --manifest-path plugins/DMarket/Cargo.toml`, `cargo test -p dlabs-http --test dmarket_plugin_test`, `cargo test -p dlabs-commerce`.

### S4.4 Publisher submission (outbound) and status replies
- **Status:** done. `0003_outbound_submissions.sql`; `src/submission.rs` (validation, root-manifest read, artifact store, local announce or mailbox+blob delivery with a recorded `sent|failed`, resend, inbound review answer guarded by the targeted signer); routes `GET/POST /submissions`, `POST /submissions/:id/resend`; the package route body limit is 65 MiB; mailboxes `dmarket-ops` and `dmarket-submissions` granted. Test: `a_submission_to_a_remote_signer_is_pinned_and_only_that_signer_may_review_it`.
- **Was:** no submission code, table or routes existed in Rust.
- **Upstream:** 29ec5cf: `Submission/{OutboundSubmission,PackageManifest,SubmissionTopic,SubmissionMailReceived,LocalSubmissionCreated}.php`, `Http/Controllers/DMarketSubmissionController.php`, `Listeners/{SubmissionMailboxListener,SubmissionStatusListener}.php`, migration `2026_11_26_000004_create_dmarket_outbound_submissions_table.php`.
- **Rust target:** new `plugins/DMarket/server/migrations/0003_outbound_submissions.sql`, new `src/submission.rs`, `src/routes.rs`, `src/inbound.rs`, `manifest.json`, `crates/dlabs-plugin-sdk/src/http.rs` (multipart from S4.2).
- **Change:**
  - Table `dmarket_outbound_submissions`:
    - `id INTEGER PK AUTOINCREMENT`, `submission_id TEXT UNIQUE NOT NULL`, `target_signer_endpoint_id TEXT`
    - `product_id`, `display_name`, `payload_json TEXT NOT NULL`
    - `artifact_path`, `artifact_sha256`, `artifact_size INTEGER`
    - `status DEFAULT 'pending_review'`, `delivery DEFAULT 'local'`
    - `reviewer_note`, `reviewed_at`, `created_at`, `updated_at`
  - `GET /submissions` → `{submissions:[payload_json + target_signer_endpoint_id, status, delivery, reviewer_note, reviewed_at, created_at]}`, newest first.
  - `POST /submissions` (multipart) validation:
    - `publisher_name` ≤120
    - `product_id` matching `^(plugin|widget):[a-z0-9-]+$` ≤120
    - `display_name` ≤120
    - `category` in `development|productivity|communication|utilities|operations|system`
    - `icon` ≤60, default `package`
    - `tagline` ≤200, `description` ≤4000
    - `price_annual_idr` 0..1e8, `price_lifetime_idr` 0..5e8 or null
    - `min_kernel` ≤32, defaulting to manifest `compat.min_kernel`, then `1.3.0`
    - `artifact` zip ≤64 MiB
    - `target_signer_endpoint_id` 64-hex, optional
  - `POST /submissions` behavior:
    - Read `manifest.json` from the zip root (existing `zip` dep). If it is missing, return 422 `"The archive has no manifest.json at its root; build it with plugin:pack or widget:pack."`.
    - Store the zip at `files` scope `data`, `dmarket/submissions/{sha256}.zip`. Generate `submission_id = "sub-" + 12 lowercase chars`.
    - A target equal to `p2p::identity()` is treated as null. With no target, emit `bus::publish("dmarket.local-submission-created", row)` and respond 201.
    - With a target, `blob-put` the zip and `mailbox_send_frame(target, "dmarket-ops", "app-submission", submission_id, payload)`. Set `delivery=sent`, or `failed` if the send fails. Respond 201.
  - `POST /submissions/:submissionId/resend`: 422 for a local row, 502 on failure, 200 with the record on success.
  - Inbound handlers:
    - `("mailbox","dmarket-ops")` + `app-submission` with a 64-hex sender → `bus::publish("dmarket.submission-mail-received", {payload, sender})`.
    - `("mailbox","dmarket-submissions")` + `app-submission-status`, status in `changes_requested|rejected|published` → update the row only `WHERE submission_id=? AND target_signer_endpoint_id=frame.sender`. `reviewer_note` is cut to 1000 chars and `reviewed_at` is set to now.
  - `manifest.json`:
    - `p2p.mailboxes += ["dmarket-ops","dmarket-submissions"]`
    - `files: [{scope:"data", access:"rw"}]` (match the `permissions.rs` file-scope format)
    - `bus: true` is already granted
  - The global `DefaultBodyLimit` is 25 MiB (`router.rs:630`), which is below upstream's 64 MiB artifact cap. Raise it for `/api/plugins/{slug}/{*path}`, or document 25 MiB.
  - `PackageManifest::problem` is consumed only by DMarketOps (review side, not in this repo). Port it only when that consumer exists.
- **Tests to port:** `AppStoreRedesignTest::{submission_to_a_remote_signer_pins_the_zip_and_sends_the_mailbox, review_status_is_only_accepted_from_the_signer_it_was_sent_to}` → `dmarket_plugin_test.rs`.
- **Depends on:** S4.2
- **Verify:** `cargo test -p dlabs-http --test dmarket_plugin_test`, `cargo test -p dlabs-plugin-sdk`.

### S4.5 Nearby discovery, connect and catch-up from a peer
- **Status:** done, with one known limit. WIT `lan-neighbors`, `online-peers`, `contact-upsert` (trusted is refused: trust needs mDNS or a QR) and `feed-subscribe` (needs a declared feed); `P2pHandle::online_peer_ids`; `src/discovery.rs` lists reachable contacts and LAN neighbours with the offers they sell, connect upserts the contact, subscribes the catalog feed and queues `catch-up-peer` at 0/20/90 s; `MarketStore::verified_offers`. Tests: `discovery_lists_nothing_when_quiet_and_connect_queues_its_catch_ups` plus the module's unit tests.
- **Limit:** the license-forest feed does not exist in core yet, so connect subscribes the catalog only (as this task allowed).
- **Was:** there were no `/discovery/*` guest routes. The host has `P2pHandle::lan_neighbors` (`crates/dlabs-p2p/src/boot.rs:659`), `contact_upsert` (`:568`) and `feed_subscribe` (`:456`), but none is exposed to guests.
- **Upstream:** 32249bb, 29ec5cf: `Discovery/NearbyDiscoveryService.php`, `Jobs/CatchUpFromPeerJob.php`, `DMarketBuyerController::{discoveryNearby,discoveryConnect}`.
- **Rust target:** `p2p.wit` and the SDK and host capability files from S4.2; new `plugins/DMarket/src/discovery.rs`, `src/routes.rs`, `src/lib.rs` (job), `manifest.json`.
- **Change:**
  - New WIT calls:
    - `lan-neighbors() -> string` (JSON)
    - `online-peers() -> string`; needs a new `P2pHandle` accessor over `online_peers`
    - `contact-upsert(endpoint, trusted: bool)`
    - `feed-subscribe(feed-id, members: list<string>)`, gated by `receives_feed`
  - `GET /discovery/nearby` → `{reachable_contacts:[{endpoint_id, display_name, trusted, online:true, transport:"contact_p2p", apps}], nearby_peers:[{endpoint_id, display_name, transport:"lan_mdns", trust_status: verified_mirror|trusted_contact|unknown_peer, online:true, apps}]}`.
    - `apps` = `{product_id, display_name, offer_id, amount_minor, currency}` for offers whose seller is that endpoint.
    - A LAN neighbour is listed even when it is also a contact; self is excluded.
    - A contact counts as reachable if it is online or its `last_ok` is within 15 min.
    - Display-name order:
      - LAN: `local_name`, `user_data`, `name`, `nickname`, `Peer-<8>`
      - contact: `local_name`, `nickname`, `substr(id,0,12)`
    - P2P errors give empty lists, never a failure.
  - `POST /discovery/connect {endpoint_id 64-hex}`:
    - upsert the contact as untrusted, then `feed_subscribe(license_forest_feed, [id])` and `feed_subscribe(catalog_feed_id, [id])`
    - 502 `{message}` on error
    - enqueue job `catch-up-peer {endpoint_id}` with delays 0, 20, 90 s
    - respond `{connected:true, endpoint_id}`
  - The catch-up job re-subscribes both feeds for that peer. `P2pInbound::sync_feeds`/`drain` (`crates/dlabs-http/src/plugin_runtime.rs:342`) replays the inventory.
  - Manifest: `p2p.feeds += license forest app` (exact app name depends on core). `LicenseTopic::feedId = sha256("dlabsos-license-forest-v1:"+network)`, and no `license-forest` id exists in `crates/`.
- **Tests to port:** `AppStoreRedesignTest::{nearby_discovery_lists_lan_neighbours_even_when_mdns_made_them_contacts, …_connect_feed_sync (asserts 3 catch-up jobs)}` → `dmarket_plugin_test.rs` with `start_test_p2p`.
- **Depends on:** S4.2. Also core: a license-forest feed in Rust (outside S4). Until then, connect subscribes the catalog feed only and returns 502 if the license feed cannot be subscribed.
- **Verify:** `cargo test -p dlabs-p2p`, `cargo test -p dlabs-http --test dmarket_plugin_test`.

### S4.6 Offer versions, withdrawal by expiry, free offers
- **Status:** done (the demo seeder is S4.6b). `MarketStore::{versions,verified_offer_by_id,is_current_offer,is_free_offer,product_allowed_term_days}`; `offers_for_product` lists the current version per `(seller, offer_id)` newest first; the verifier now refuses only not-yet-started offers; `POST /orders` takes an optional `offer_hash` that pins the version; a free offer's order is approved straight from `submitted`; a valid product ingest deletes the `seed-%` demo rows of its id. Test: `an_offer_version_replaces_the_old_one_and_a_free_order_skips_payment` (+ the verifier case in `dmarket_parity_test`).
- **Was:**
  - `MarketStore::verified_offer_by_id` takes `LIMIT 1` with no ordering (`catalog.rs:735-753`).
  - `offers_for_product` does not deduplicate (`:756-770`).
  - The verifier rejects expired offers (`catalog.rs:351`).
  - `transition_allowed` lacks `submitted→approved` (`order.rs:56-73`; twin at `crates/dlabs-commerce/src/order/state_machine.rs:20-52`).
  - `LicenseOrderInbox::ingest_approved` requires `payment_reported` (`order.rs:787`).
- **Upstream:** ee04d4d: `Catalog/{MarketStore,CatalogVerifier}.php`, `Order/{OrderService,LicenseOrderInbox}.php`, `app/Commerce/Order/OrderStateMachine.php`, `DMarketBuyerController::storeOrder`.
- **Rust target:** `plugins/DMarket/src/{catalog,order,routes}.rs`; mirror the state machine in `crates/dlabs-commerce/src/order/state_machine.rs`.
- **Change:**
  - Verifier: the time check becomes only `valid_from > now` → `"Offer is not valid now (not yet started)."`. An expired version still verifies.
  - `versions(offer_id, now)`: `valid`, not revoked, `valid_from <= now`, `ORDER BY valid_from DESC, valid_until ASC, content_hash ASC`.
  - `offers_for_product`: same order, deduplicate on `(seller_cert_id, offer_id)` first, then keep `valid_until >= now AND valid_until > valid_from`.
  - `verified_offer_by_id(offer_id, now)` returns the current version, or `None` when more than one `seller_cert_id` uses the id.
  - `is_current_offer(offer, now)`: the head of `versions` for its seller has the same hash, `is_valid_at(now)` holds, and `valid_until > valid_from`.
  - `is_free_offer(hash, now: Option)` and `product_allowed_term_days(product_id, days)` (any verified version).
  - `OrderService::submit(…, offer_hash: Option)`:
    - The hash pins the version, and its `offer_id` must match.
    - Errors: `"Offer \"{id}\" not found or not yet verified in MarketStore, or published by more than one seller."` and `"…is not on sale now (expired, withdrawn, replaced by a newer version, or not yet started)."`.
  - `POST /orders` takes `offer_hash` (nullable, 64 chars).
  - State machine (license vertical): add `submitted → approved`.
  - `ingest_approved`: accept from `payment_reported`, or from `submitted` when `is_free_offer(request.offer_hash)`.
  - Demo-row rule (32249bb): after a valid `ingest_product`, delete rows of that product whose `signature LIKE 'seed-%'` from products and offers.
  - Demo seeder `[INFERENCE design]`: split out as **S4.6b** (below). It needs a new CLI subcommand nobody calls yet; the order/catalog rules above do not depend on it.
- **Tests to port:**
  - `OfferVersionTest.php` (4 cases) → `dmarket_plugin_test.rs`; the DB is only real under wasm, since the native `db::query` stub returns empty.
  - `CatalogRevocationSweepTest` `verified_offer_by_id(…, now)` call sites.
  - `OrderServiceTest::submit_offer_from_later_revoked_cert_is_rejected` (by-id path).
  - `DMarketBuyerControllerTest::a_genuine_product_arriving_after_the_demo_seed_removes_the_demo_rows`.
  - `AppStoreRedesignTest::{catalog_seeder_creates_pro_bundle…, demo_seed_never_shadows…}`.
  - `transition_allowed` cases → `dmarket_parity_test.rs` and `crates/dlabs-commerce/tests/order_state_machine_test.rs`.
- **Depends on:** S4.1, S3.6 (license `submitted → approved` transition in `dlabs-commerce` and the DMarket mirror)
- **Verify:** `cargo test --manifest-path plugins/DMarket/Cargo.toml`, `cargo test -p dlabs-commerce --test order_state_machine_test`, `cargo test -p dlabs-http --test dmarket_plugin_test`.

### S4.6b Demo catalog seeder
- **Status:** done. `plugins/DMarket/src/seeder.rs` ports the 17 curated entries and writes them as `seed-*` rows (valid, unsigned) with an annual offer each and a lifetime offer where the entry has one; `POST /catalog/seed` and `POST /catalog/purge` require `{"force": true}` instead of a CLI subcommand, because the host has no generic extension-call route and one guest route is smaller than a new platform surface. A genuinely signed product of the same id wins (the seed skips ids with a real row, and `purge_seed_rows` removes the demo rows on ingest).
- **Upstream:** 32249bb `Catalog/CatalogSeeder.php` (entries, seed, purge), `CatalogSeederTest`.
- **Test:** `the_demo_catalog_fills_an_empty_store_and_never_shadows_a_signed_product` (force guard, 17 products, bundle pricing, signed row wins, purge).

### S4.7 Sender-checked order frames
- **Status:** done. Every `ingest_*` takes `sender`; a request is dropped unless it speaks for its reply address, accept/payment/approval need `sent_by_counterparty`, and a status notice may only close (`cancelled|rejected|expired`) an order for its counterparty. `OrderRecord::counterparty()` falls back to the request fields. Test: `an_order_is_only_taken_from_the_node_it_names_and_only_its_seller_may_advance_it`.
- **Upstream:** ee04d4d: `Listeners/LicenseOrderMailboxListener.php`, `OrderService::{ingestIncomingRequest,ingestAccepted,ingestPaymentReported,ingestStatusNotice}`, `LicenseOrderInbox::ingestApproved`, `app/Commerce/Order/OrderRecords::{sentByCounterparty,counterpartyOf}`.
- **Rust target:** `plugins/DMarket/src/{inbound,order}.rs`.
- **Change:**
  - Pass `sender: Option<&str>` (`None` only for in-process callers).
  - `sent_by_counterparty`: `None`, or non-empty and equal to `counterparty()`.
  - `counterparty()` fallback: a buyer uses `request.seller_endpoint_id`, a seller uses `request.buyer_reply_address.endpoint_id`.
  - Order request: drop it unless `sender == buyer_reply_address.endpoint_id`.
  - Accepted, payment-reported and approved: drop unless `sent_by_counterparty`.
  - Status notice:
    - only `cancelled|rejected|expired`, never `approved`
    - the record is `find_any`
    - must be `sent_by_counterparty`
    - the transition must be allowed
- **Tests to port:**
  - `LicenseOrderMailboxListenerTest::listener_drops_an_order_request_sent_by_another_node_than_its_reply_address`.
  - `OrderServiceTest::{an_order_is_only_taken_from_the_node_it_names_as_reply_address, an_acceptance_from_anyone_but_the_seller_is_ignored, a_status_notice_never_approves_and_only_the_counterparty_may_close_an_order}`.
  - All go to `dmarket_plugin_test.rs`, extending `signed_order_*_frame(…, sender)` (`:317`, `:340`).
- **Depends on:** S4.6, S3.6 (`sent_by_counterparty`)
- **Verify:** `cargo test -p dlabs-http --test dmarket_plugin_test`.

### S4.8 App Store UI redesign (storefront, bundles, discovery, submit page, payment channels, buyer key)
- **Status:** done for the shipped routes. The upstream frontend at the working tree is in place (`store/market.svelte.js`, `lib/format.js`, storefront components incl. `Discover`, `Catalog`, `ProductDetail`, `MyOrders`, `MyLicenses`, `Stores`, `StoreDetail`, `SubmitAppPage`, `PackagesPage`, `CreateBuyerKeyDialog`, `ReportPaymentDialog`, `PaymentChannelList`), plus `GET /local-plugins` for the submit shortcut. **Org and reseller modes are not mounted** (`OrgWorkspace`, `ResellerPage`): their routes are S4.15/S4.16 (W4). The bundle builds and the dev app serves it (155 KB); `lang/en.json` and `id.json` hold the same 298 keys.
- **Was:** Rust `plugins/DMarket/frontend` looks like the pre-range version: there is no `components/developer/`, `CreateBuyerKeyDialog.svelte` or `PaymentChannelList.svelte`, and the store has no `/discovery`, `/submissions` or `/buyer-key` calls (`store/market.svelte.js`). Every `@dlabsos/ui` primitive the new UI uses is exported in `resources/js/kernel/components/ui/index.js`.
- **Upstream:** 32249bb, 29ec5cf, ee04d4d: `plugins/DMarket/frontend/**`.
- **Rust target:** `plugins/DMarket/frontend/**`, `plugins/DMarket/frontend/dist/*` (rebuilt).
- **Change:**
  - For each file, check with `git -C ../core-ori/core diff 684a272 57d0e9d -- plugins/DMarket/frontend/<f> > /tmp/x.diff && git apply --check /tmp/x.diff`.
  - Expected **apply clean**: `App.svelte`, `store/market.svelte.js` (FormData-aware `apiFetch`, discovery, submissions, buyer key), `lib/format.js` (asset URLs `/assets/{blob}?peer=`, `/plugins/{slug}/assets/{f}`), `lib/status.js`, `lang/{en,id}.json`, `components/storefront/{Catalog,Discover,MyOrders,MyLicenses,ProductCard,ProductDetail,ReportPaymentDialog}.svelte`, `components/packages/PackagesPage.svelte`.
  - **Copy new**: `components/developer/SubmitAppPage.svelte`, `components/storefront/{CreateBuyerKeyDialog,PaymentChannelList}.svelte`.
  - Any file that fails both `--check` and `--check -R` needs a **manual merge**.
  - Backend parity needed for bundles (Packages page, 32249bb `DMarketPackageController::index`/`latestOrderFor`):
    - `handle_packages_index` (`routes.rs:226-262`) expands an active license whose verified product has `bundle_items` into those items.
    - `OrderRecords::latest_buyer_order_for` excludes cancelled, rejected and expired orders, and falls back to an order whose requested product's `bundle_items` contains the id.
- **Tests to port:** none upstream (no `frontend/lib/__tests__`). Bundle expansion goes into the `dmarket_plugin_test.rs` `test_licenses_and_packages_routes` scenario.
- **Depends on:** S4.2-S4.6 (routes the UI calls), S1.1, S1.2 (kernel `PageHeader`, `ListPane`, `ListSection` exports)
- **Verify:** `node scripts/build-package-frontend.mjs plugins/DMarket`, `pnpm build`, a browser check of the Discover, Detail, Report-payment and Submit pages (`qa-verification-engineer`).

### S4.9 Multi-node E2E harness
- **Status:** done, with the run still an owner action. `plugins/DMarket/harness/e2e.sh` drives the Rust API and the `dlabs-server` CLI (`package pack`, `license root-keygen|cert-issue|certs-export`, `key issue`) over the native `dlabsos-server:e2e` image; `docker-compose.e2e-{local,vps}.yml` carry the topology. Steps 0-7: mDNS gate, ceremony, signed publish, discovery/connect, orders through approval, package fetch/install plus the S9.1 image check, submission review by DMarket Ops, free offer/version/withdrawal. Cross-node trust uses `license certs-export`/`certs-import` (new, same pipeline as P2P ingest) until the license-forest feed lands. `bash -n` passes; the two-host run has not been executed yet.
- **Upstream:** 29ec5cf: `harness/{e2e.sh,docker-compose.e2e-local.yml,docker-compose.e2e-vps.yml}`, `docs/90-e2e-harness.md`.
- **Rust target:** `plugins/DMarket/harness/{e2e.sh,docker-compose.e2e-local.yml,docker-compose.e2e-vps.yml}` (manual rewrite).
- **Change:**
  - Replace the artisan calls with `dlabs-server package {pack|install}`, `license seed-root-policy`, `p2p reload`, and the HTTP routes above.
  - Keep the topology and env: blank `P2P_PRESENCE_URL`, `LICENSING_ROOT_*`, ports bound to 127.0.0.1.
  - Steps 0 (mdns), 3 (discovery), 4 (assets) and 6 (bundle) are buyer-side and portable now.
  - Steps 1, 2, 5, 7 and 8 need the seller and review packages (DMarketOps, DMarketIssuance/Governance), which do not exist in this repo.
- **Tests to port:** n/a (shell harness).
- **Depends on:** S4.1-S4.8, plus Rust ports of the seller packages.
- **Verify:** `bash -n plugins/DMarket/harness/e2e.sh`; `plugins/DMarket/harness/e2e.sh up --fresh && … run` on the two hosts (owner action).

### S4.10 Docs: implemented-behavior docs and plan docs
- **Status:** done. Added `90-e2e-harness.md`; updated `00-overview` (commerce scope, four modes), `32` (optional storefront fields/assets, offer versions, store-signed offers), `35` (implemented state machine, free offers, sender-checked status frames, channel check), `70` (Rust scoreboard), `README`, `pending-work.yml`; the single-store-key plan is already in core with its index row, and `11-key-protection.md` now points to it. All relative links resolve.
- **Upstream:** 29ec5cf, 32249bb, ee04d4d (behavior docs); 9f1d2fa, 4384244, d552630 (plans).
- **Rust target:** `plugins/DMarket/docs/`, `docs/10-planning/`, `docs/README.md`, `docs/00-reference/60-licensing/11-key-protection.md`.
- **Change:**
  - **Behavior docs**, written after S4.1-S4.9 and adapted to Rust module names (`src/catalog.rs::MarketStore`, not PHP classes):
    - new `45-publisher-submission.md` and `90-e2e-harness.md`
    - update `00-overview.md`, `32-market-catalog-and-discovery.md` (optional hashed fields, assets, offer versions), `35-order-protocol.md` (`Submitted→Approved` for free offers, sender rules), `70-next-steps.md`, `README.md`, `pending-work.yml`
  - **Plan-only docs (no code):**
    - copy `46-operator-package-consolidation.md`, `47-store-identity-trust-tiers-and-submission.md`, `48-seller-abilities-and-payment-profile.md` into `plugins/DMarket/docs/`
    - copy `docs/10-planning/50-dmarket-single-store-key-and-pin.md` into core `docs/10-planning/`, plus the `docs/README.md` index row and the `11-key-protection.md` pointer line
  - Which plan commit wrote which file is `[INFERENCE]`: 9f1d2fa → single store key + PIN plan; 4384244 → doc 47; d552630 → doc 48 and the cutover/boundary rules in 46.
  - Rewrite PHP paths in the plans (`app/KeyVault/`, `CertResolver`, `ChainVerifier`) to `crates/dlabs-keyvault`, `crates/dlabs-licensing`.
- **Tests to port:** -
- **Depends on:** S4.1-S4.9 (behavior docs only). The plan docs can land first.
- **Verify:** check links with `rg -n '\]\(' plugins/DMarket/docs docs/10-planning` and confirm each target exists.

### S4.11 Store operation phases A-H: tiers, order flow, issuance, telemetry, device secrets, package consolidation
- **Status:** todo, split into the sub-tasks below (one phase per commit, as upstream's `20e6192` groups them). 128 files, about 10.7k lines.
- **Order:** A → B → C → D → E → F → G → H. A is what lets a node sign its own catalog, so W1's two-node acceptance and S4.8's storefront both wait on it.
- **Rules for every phase:** migrations are new append-only files (`0004_*` onwards); a new signed field stays out of `payload()` when `None`; a phase is done only when its own tests and the previous phase's tests pass.

| Phase | Scope | Rust target | Depends on |
|---|---|---|---|
| **S4.11.A** Store identity and keys — **done** | `StoreProfile` signed with the `store` role, tiers `dlabs|verified|community`, `0004_store_profiles_and_trust.sql`, monotonic `store_version` ingest, community trust/untrust, install guard; `crates/dlabs-licensing` gains `OBJECT_STORE_PROFILE`/`OBJECT_REVIEW_ENDORSEMENT`. The device-secret resolver and PIN vault are **not** ported yet: the host already wraps with `MachineIdResolver`, and the PIN flow belongs with the unlock UI (S4.8). Test: `a_node_signs_its_own_store_profile_once_per_version_and_the_buyer_chooses_trust` | | - |
| **S4.11.B** Signed publishing — **done** | `src/publish.rs` builds, signs (with the `operational` role key), ingests locally and broadcasts a product or an offer, including its signed endpoint binding and canonical channels/hashed assets; `feed-append` added to WIT/host/SDK so a publish reaches subscribers. Routes `POST /seller/key` (one key per node), `GET /seller/signers`, `POST /seller/products`, `POST /seller/offers`. Not ported: `payment-qris` upload (the seller can pass a `qris_blob_id` that `POST /orders/:id/payment-proof`-style blob put already produces) and the `signer/verify` probe. Test: `a_seller_publishes_a_signed_product_and_offer_that_a_buyer_can_order` | | A |
| **S4.11.C** Order flow — **done** | `accept` (signs `OrderAccepted`, sends before recording), `reject`/`expire`, `approve` (D), `GET /seller/orders`, and `0008_order_payments.sql`: every report is kept, so a paid order is approved only when the claimed transfers cover the signed amount (a legacy single report still counts). Remaining only: the buyer's proof view, which is S4.8. Tests: `a_seller_accepts_or_closes_an_order_only_when_the_buyer_can_be_told`, `a_paid_order_is_approved_only_when_the_transfers_cover_the_offer`, `approving_a_free_order_issues_a_license_the_buyer_can_import` | `plugins/DMarket/src/order.rs`, routes | B |
| **S4.11.D** Issuance — **done** | New host call `licensing.issue-issuer-event` runs the core `LicenseIngestPipeline` (cert capability, signature, revocation, chain continuity) and answers `{outcome, event_hash, reason}`. The guest keeps its chain head, published events and private payload vault in `0005_issuance.sql`; `issuance::{issue, assemble_bundle}` continue the forest, sign with the issuer key and assemble a bundle with the issuer cert and its priors. `OrderService::approve` checks the order's offer really belongs to that cert, only approves a free order from `submitted` (or a paid one from `payment_reported`), records the approval first (upstream's order), then sends `order-approved` and the `license-bundle`. Route `POST /seller/orders/:id/approve`. Not ported: the standalone key/license CLI commands (they wrap these paths and belong with the operator UI). Test: `approving_a_free_order_issues_a_license_the_buyer_can_import` (full loop: publish → approve → core event valid → buyer imports the bundle → entitlement active → order delivered) | | C |
| **S4.11.E** Release publishing — **done** | `src/publish.rs::{publish_release, withdraw_release}`: read the zip's manifest and hashes with `ArtifactInspector`, sign the `PackageRelease` with the `release-signer` role, ingest it locally, share the bytes as a pinned blob and broadcast; withdrawing signs a `PackageWithdrawal` with the same cert and only for a release that cert published. Routes `GET /seller/releases`, `POST /seller/releases` (multipart), `POST /seller/releases/:id/withdraw`; `PackageStore::verified_releases`. Not ported: `POST /keys` and `POST /certs` (key/cert requests) — they belong with governance (P2.1) and the UI (S4.8). Test: `a_seller_publishes_a_release_for_its_product_and_can_withdraw_it` | | B |
| **S4.11.F** Telemetry and ratings — **done** | `src/telemetry.rs`: sanitizer (home paths incl. Windows, bearer tokens, env-like secrets, byte/frame caps), `InstallReport`/`ErrorReport` signed by the buyer, ingest guarded by the report's store pubkey and the buyer signature, a five-minute per-fingerprint burst dedupe, grouped-error and install summaries, and `BuyerRating` kept only when the license is in this node's entitlement cache. Buyer routes `POST /telemetry/report-install|report-error`, `POST /ratings/publish`; store routes `POST /telemetry/install|error`, `GET /ratings/:productId`, `POST /ratings`; mailbox app `dmarket-telemetry` delivers them. Test: `a_store_keeps_signed_install_and_error_reports_and_only_licensed_ratings` | | A |
| **S4.11.G** Decentralized migration — **done** | `src/migration.rs`: signed `MigrationRequest` (object type `migration-request`), `0007_license_migrations.sql`, a 72-hour claim wait with a 3-day grace extension, answer only by the old device key, claim only after the wait, and `licenses_moved_away` for the old node's guard. Routes `GET/POST /migrations`, `POST /migrations/:id/{accept,reject,claim}`; the request is signed in the guest with the buyer key (same pattern as ratings). Not ported: the store-issued renewal that starts from the acceptance date (`computeRenewalExpiry`) — it needs the renewal flow of D. Test: `a_license_moves_to_a_new_device_only_by_its_old_key_or_a_three_day_wait` | | D |
| **S4.11.H** Consolidation and docs | Delete the folded store components/frontend, move docs 45/46/47/48/49 and the core `50-dmarket-single-store-key-and-pin` plan, core gate prep (`config/licensing` → n/a until the gate is armed), `LicenseExpiryReminder` | `plugins/DMarket/docs`, `docs/10-planning`, `frontend/**` | A-G |

- **Tests to port:** the 16 `plugins/DMarket/Tests/Feature/*` files added or changed in `20e6192` (grouped per phase above), plus `tests/Unit/KeyVault/*` and `tests/Unit/Commerce/OrderStateMachineTest.php` → `crates/dlabs-commerce`/`dlabs-keyvault`.
- **Verify per phase:** `cargo test --manifest-path plugins/DMarket/Cargo.toml`, wasm rebuild, `cargo test -p dlabs-http --test dmarket_plugin_test`.

### S4.12 Local-plugin publishment simplified, store pages standardized
- **Status:** done. The frontend copied at the working tree already folds the store pages (no `components/store/*`), and `POST /submissions` now packs a locally installed plugin when `local_plugin_slug` is sent instead of an `artifact` (`packages.pack` in the guest, product id from the packed manifest). Test: `a_locally_installed_plugin_is_packed_for_submission_without_a_zip_upload`.
- **Was:** Upstream `caa958f` + `fb19def` rework the publisher flow (`DMarketSubmissionController`, `SubmitAppPage.svelte`, `DMarketLocalPluginSubmissionTest`) and delete the nine `frontend/components/store/*` files added by `20e6192`, folding them into the storefront pages (`Discover`, `MyLicenses`, `MyOrders`, `ProductDetail`, `PackagesPage`, `store/market.svelte.js`, `lang`).
- **Rust target:** `plugins/DMarket/frontend/**` (copy the files at `fb19def`, not at `20e6192`: the store components no longer exist), `plugins/DMarket/src/routes.rs` (submission controller changes).
- **Change:** apply the combined `20e6192..fb19def` diff for the frontend after S4.11 and S4.8; port the controller rule (a locally installed plugin is publishable without a manual manifest upload) and its test.
- **Tests to port:** `DMarketLocalPluginSubmissionTest.php`.
- **Depends on:** S4.4 (submission), S4.8 (UI).
- **Verify:** `node scripts/build-package-frontend.mjs plugins/DMarket`, `pnpm build`, browser check of the Submit page.

### S4.13 Storefront i18n cleanup
- **Status:** done. The frontend (and its `lang/en.json`/`id.json`) is the worked-tree version, which already carries the `fb19def` cleanup; both files hold the same 298 keys.
- **Was:** Upstream `fb19def` trims duplicate headings, unused i18n keys and the legacy store components; `plugins/DMarket/frontend/lang/{en,id}.json` in Rust still carries the pre-range keys plus whatever S4.8/S4.12 add.
- **Rust target:** `plugins/DMarket/frontend/lang/{en,id}.json`, the affected `.svelte` files.
- **Change:** apply the `fb19def` part of the diff; the two lang files must stay key-identical.
- **Tests to port:** -
- **Depends on:** S4.12.
- **Verify:** compare the key sets of `plugins/DMarket/frontend/lang/en.json` and `id.json` (script in the commit), then `pnpm build`.

### S4.14 Stores directory, StoreDetail storefront and the StoreProfile gate
- **Status:** done. The directory, the signed profile (GET/PUT `/store-profile`, GET `/stores`, trust), the storefront and the profile dialog are in; a submission without `publisher_name` takes the own profile's `display_name`, and with neither answers 422 `Store profile must be created before submitting an app.` Tests: `a_node_signs_its_own_store_profile_once_per_version_and_the_buyer_chooses_trust`, `a_locally_installed_plugin_is_packed_for_submission_without_a_zip_upload`, `a_submission_defaults_the_publisher_name_to_the_own_store_profile`.
- **Upstream:** a8bf5ea, plus the DMarket parts of ba9a90d (`StoreProfileDialog` on the new dialog parts) and a6cc086 (`App.svelte` layout props).
  - `DMarketBuyerController`: `GET stores` (one bucket per store from catalog certs, contacts and nearby peers; own store first), `GET store-profile`, `PUT store-profile`. The model is `StoreProfile` on `dmarket_store_profiles`, created by S4.11.
  - `DMarketSubmissionController`: `publisher_name` becomes optional and defaults to the own store profile's `display_name`; with neither, the response is 422 `Store profile must be created before submitting an app.`
  - Frontend: `Stores.svelte`, `StoreDetail.svelte` (the store's storefront), `StoreProfileDialog.svelte`, changes to `Discover`, `ProductDetail`, `SubmitAppPage`, `store/market.svelte.js`.
- **Rust target:** `plugins/DMarket/src/routes.rs` (three routes and the submission rule), a store-profile module next to `catalog.rs`, `plugins/DMarket/frontend/**`.
- **Change:**
  - copy new: `Stores.svelte`, `StoreDetail.svelte`, `StoreProfileDialog.svelte`.
  - manual merge: `App.svelte`, `Discover.svelte`, `ProductDetail.svelte`, `store/market.svelte.js`, `lang/{en,id}.json`; take `SubmitAppPage.svelte` whole once S4.8 created it.
- **Tests to port:** `DMarketStoresTest.php` (`test_store_profile_can_be_created_and_retrieved`, `test_stores_endpoint_includes_own_store_with_profile`) and `DMarketLocalPluginSubmissionTest.php` (`test_submit_without_store_profile_or_publisher_name_returns_422`, `test_submit_by_local_plugin_slug_uses_own_store_profile_and_auto_packs`), through the wasm in `crates/dlabs-http/tests/dmarket_plugin_test.rs`.
- **Depends on:** S4.11 (`dmarket_store_profiles`), S4.12 (submission), S1.12 (dialog parts).
- **Verify:** wasm rebuild, `cargo test -p dlabs-http --test dmarket_plugin_test`, `node scripts/build-package-frontend.mjs plugins/DMarket`. Manual: Stores lists the own store first; Submit without a profile asks for one.

### S4.15 Member Organization mode (client of DLicenseOrg)
- **Status:** done. `plugins/DMarket/src/org.rs` + migration `0009_org_client.sql`: `GET /org/status`, `POST /org/join`, `POST /org/leave`, `POST /org/requests`; the `dlicense-org` frames `org-join-decision`, `org-request-decision`, `org-seat-revoked` are ingested (a decision from a peer that is not the joined org is ignored). The UI is the copied `components/org/OrgWorkspace.svelte` under a new sidebar mode. Test: `a_member_joins_an_organization_requests_a_seat_and_loses_it_when_revoked`.
- **Upstream:** a3b0695, with the 422 handling of 3c1a4f6 and the `ctx.apiBase` fix of 37f03ad.
  - `OrgClientService` talks to the organization over mailbox app `dlicense-org`. Outbound: `org-join-request`, `org-license-request`. Inbound (`OrgClientMailboxListener`): `org-join-decision`, `org-request-decision`, `org-seat-revoked`.
  - Routes under `org/`: `GET status`, `POST join`, `POST leave`, `POST requests`.
  - Tables (migration `2026_11_27_000004`): `dmarket_org_memberships` (org id/name/pubkey/endpoint, member id, member node pubkey, display name, department, status `pending|active|rejected|left`, `enrolled_at`) and `dmarket_org_client_requests` (request id, org, product id, offer hash, request type, term days, status).
  - Frontend: `components/org/OrgWorkspace.svelte`, a new mode in `App.svelte`, lang keys.
- **Rust target:** `plugins/DMarket/src/org.rs` (new), `inbound.rs` (route `dlicense-org` frames), `routes.rs`, a new append-only `plugins/DMarket/server/migrations/NNNN_org_client.sql` after the S4.x migrations, the DMarket manifest mailbox grant for `dlicense-org` (`receives_mailbox` in `crates/dlabs-plugin-host/src/permissions.rs`), `frontend/components/org/OrgWorkspace.svelte`.
- **Change:** copy new `OrgWorkspace.svelte` at `e3b808c` (it already carries 37f03ad and 3c1a4f6); manual merge of `App.svelte` and lang. Port the service and listener; validation failures answer 422 with the upstream messages.
- **Tests to port:** `DMarketOrgClientTest.php` ("member node can join organization, submit request, and receive decisions": join is `pending`, then inbound `org-join-decision` and `org-request-decision` frames update the rows), plus the org half of the 422 case in `DMarketResellerTest.php`. Upstream has no test for `org-seat-revoked`; add one.
- **Depends on:** S4.14 (`App.svelte` modes), S4.11.
- **Verify:** wasm rebuild, `cargo test -p dlabs-http --test dmarket_plugin_test`, `cargo test --manifest-path plugins/DMarket/Cargo.toml`.

### S4.16 Reseller and Influencer mode: dynamic quota, negotiation, sales
- **Status:** done. `plugins/DMarket/src/reseller.rs` + migration `0010_reseller.sql`: `GET /reseller/overview`, `POST /reseller/apply`, `.../accept-counter`, `.../issue`, `POST /reseller/store/policy`, `.../agreements/:id/review`, `.../quota`, `.../sales/:id/settle`; frames `reseller-apply|decision|counter-accept|quota-update|sale-request|sale-settled`. `local_reseller_certs` resolves the cert ids of this node's agreements through the core cert store (the guest has no cert listing; upstream's `CertSigning::localResellers` needs a hostcall that does not exist). Test: `a_reseller_applies_gets_a_counter_offer_and_the_store_settles_the_sale`.
- **Upstream:** 0405567, fixed by bd3c751 (reseller identity matching, sales scoping, UI controls), 3c1a4f6 (422s, toast and props), 37f03ad (`ctx.apiBase`).
  - Mailbox app `dmarket-reseller` (`ResellerTopic`): `reseller-apply`, `reseller-decision`, `reseller-counter-accept`, `reseller-quota-update`, `reseller-sale-request`, `reseller-sale-fulfilled`, `reseller-sale-settled`.
  - `ResellerService`: apply to a store, store policy, review with a counter-offer (percentage or nominal commission), accept counter, dynamic quota adjust, record a sale or a free influencer grant (consignment or prepaid), settle a sale; each step has its `ingest*` side.
  - Routes under `reseller/`: `GET overview`, `POST apply`, `POST agreements/{id}/accept-counter`, `POST agreements/{id}/issue`, `POST store/policy`, `POST store/agreements/{id}/review`, `POST store/agreements/{id}/quota`, `POST store/sales/{id}/settle`.
  - Tables (migration `2026_11_27_000005`): `dmarket_reseller_store_policies`, `dmarket_reseller_agreements`, `dmarket_reseller_sales`.
  - `CertSigning` gains `localResellers()` and `unlockReseller()` for `CertResolver::TYPE_RESELLER`.
  - SRS under `plugins/DMarket/docs/srs/dmarket-reseller/` (Indonesian).
  - Frontend: `components/reseller/{ResellerPage,BecomeResellerDialog}.svelte`, a mode in `App.svelte`, a "become reseller" entry in `StoreDetail.svelte`, lang keys.
- **Rust target:** `plugins/DMarket/src/reseller.rs` (new), `inbound.rs`, `routes.rs`, the reseller signer in the signing module of S4.11 over `crates/dlabs-keyvault` and `crates/dlabs-licensing` (`TYPE_RESELLER`), a new append-only migration, the manifest mailbox grant for `dmarket-reseller`, `frontend/components/reseller/**`.
- **Change:**
  - copy new: both reseller components at `e3b808c`.
  - SRS: done as a summary in English, [`plugins/DMarket/docs/50-reseller-and-influencer.md`](../../../../plugins/DMarket/docs/50-reseller-and-influencer.md). Port against it and the upstream code; do not copy the Indonesian `srs/` tree.
  - Port the service with the bd3c751 rules from the start; do not port the 0405567 behavior it corrected.
- **Tests to port:** `DMarketResellerTest.php` at `e3b808c`: apply → counter-offer → dynamic quota → commission; store auto-approve activates an influencer `free_grant`; overview matches the store `endpoint_id`, scopes sales and syncs settled sales over mailbox; reseller and org controllers answer 422, not 500, on business-rule errors.
- **Depends on:** S4.14 (`StoreDetail.svelte`), S4.11 (signing, issuance).
- **Verify:** wasm rebuild, `cargo test -p dlabs-http --test dmarket_plugin_test`. Manual on two nodes: apply, counter, accept, record a sale, settle.

## Notes
- Behavior was read from the `../core-ori/core` working tree at `57d0e9d` (S4.1-S4.13) and `e3b808c` (S4.14-S4.16); per-commit file splits and the plan-doc mapping are [INFERENCE]. Run the apply checks in S4.8 before copying.
- DB-backed behavior has to be tested through the wasm in `crates/dlabs-http/tests/dmarket_plugin_test.rs`. The native `db::query` stub returns `Vec::new()` (`crates/dlabs-plugin-sdk/src/capabilities/mod.rs:52-56`), so native tests only cover pure structs and verifiers. Rebuild `plugins/DMarket/server/backend.wasm` before every http test.
- Hash compatibility: new signed fields must be left out of `payload()` when `None`, never set to `null`, or every stored v1 product and offer changes hash.
- `crates/dlabs-commerce` has no consumers outside its own tests, but it duplicates the state machine and `PaymentReported`. Keep it in step with `plugins/DMarket/src/order.rs` (S4.3, S4.6) or remove it in a separate, agreed change.
- The guest cannot read its package dir. Bundled `public/images` need the generic host route in S4.2; serving them through a wasm `include_bytes!` would add about 2 MB of jpg.
- There is no license-forest feed in Rust: `LicenseTopic::feedId` is `sha256("dlabsos-license-forest-v1:"+network)`, and no `license-forest` id exists in `crates/`. Connect/catch-up (S4.5) covers only half of upstream until core ports it.
- "Verifying signer unlock" (ee04d4d) lives in core `app/KeyVault/Console/UnlocksKey.php` and the seller packages, not in DMarket. It is n/a here.
- The 25 MiB global body limit (`crates/dlabs-http/src/router.rs:630`) is below the 64 MiB submission cap.
- The core plan is numbered `50-…` while Rust already has `docs/10-planning/50-rust-desktop/`. Pick a free number that follows `docs/00-naming-convention.md`.
- Order: S4.1 → S4.2 → S4.3/S4.4/S4.5 → S4.6 → S4.7 → S4.8 → S4.9 → S4.10. Each migration is a new append-only file (0002, 0003).