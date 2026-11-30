# Plugin ports: DMarket family (P2)

The operator, organization and goods packages around DMarket, ported to the consolidated target in [30-php-exit-roadmap](30-php-exit-roadmap.md#decisions): DMarket carries the seller engine, `DMarket Ops` reviews submissions, `DMarketGovernance` owns Root, `DMarketGoods` stays a vertical. None can start before DMarket core reaches S4.11 in [46-upstream-sync/40-dmarket](../46-upstream-sync/40-dmarket.md). Rules and layout: [README](README.md).

## Shared rules for this group

- **No shared PHP classes in Rust.** Each guest is its own WASM component. What a package used from `App\Plugins\DMarket\...` becomes an extension DMarket exposes (`.extension(..)`, called with `packages.call-package`), or pure logic copied into a small crate only when it is a verifier that must stay byte-identical (payload canonicalization, hash, signature checks).
- **Signing stays in core.** Certificates, licenses and keys go through `crates/dlabs-licensing` and `crates/dlabs-keyvault` hostcalls (`licensing`, `keyvault`); a guest never holds a raw private key.
- **Hash compatibility.** New signed fields stay out of the payload when `None` (same rule as S4.x), or stored v1 objects change hash.
- **CLI wrappers are dropped.** An artisan command that wraps a workspace action is not ported; recovery (backup, restore, Root recovery export) and harness commands become extensions or `dlabs-server` subcommands.
- **Order:** P2.1 → P2.2 → P2.3 (with S4.15) → P2.4.

## Not ported (folded or removed)

| Repo | Where its behavior lives |
|---|---|
| `DMarketCatalog` | DMarket, My store > Products (S4.11, S4.12) |
| `DMarketOrderApproval` | DMarket, My store > Orders (S4.11) |
| `DMarketReleasePublishing` | DMarket, My store > Products; `Package/ReleasePublishService` (S4.11) |
| `DMarketIssuance`, store half: publish services, license approval and issue/renew/revoke, store key commands | DMarket `Issuance/`, `Signing/` (S4.11) |
| `DMarketReseller`, `DMarketResellerAdmin` | removed upstream until reseller delegation returns; the store-level reseller mode is S4.16 |

Their checkouts in `plugins/` stay read-only references; no GitHub repo is created for them.

### P2.1 DMarketGovernance: Root trust authority
- **Status:** done for the ceremony itself, delivered as CLI rather than a UI: `dlabs-server license root-keygen` (three Root shares into the KeyVault, genesis file with public keys only), `seed-root-policy`, `cert-issue --type operational|release-signer` and `cert-revoke`, each signing with the policy threshold and ingesting the authority event through the core pipeline. The governance *UI* (proposal drafts, per-holder signature collection over HTTP) is not ported: upstream's own bootstrap controller is an explicitly insecure prototype behind a default-off flag, and it would put Root material in the server process. Test: `apps/server/tests/license_root_test.rs` (keygen → seed → issue → revoke → chain continuity).
- **Was:** todo
- **Upstream:** `a58271b` (1 977 non-test PHP lines, 9 routes, 9 commands, 16 tests) plus the Root half of `DMarketIssuance` `5abaff4`: `RootCeremonyAggregateCommand`, `RootShareGenerateCommand`, `RootShareExportRecoveryCommand` and the cert issue/revoke services they call.
- **Rust target:** `plugins/DMarketGovernance/{Cargo.toml,src,server/migrations}`; the frontend stays.
- **Change:** RootPolicy bootstrap; ceremony draft/sign/apply (cert-issue, cert-revoke, cascade-revoke); Root share generate and recovery export; the Root-side cert request queue and verified badges. Collected signatures and the approval journal move into this guest's DB. Root material only through `keyvault`.
- **Tests to port:** the 16 Governance Pest tests and the Root-ceremony tests of `DMarketIssuance`.
- **Depends on:** S4.11, S3.4, S3.5.
- **Verify:** `cargo test --manifest-path plugins/DMarketGovernance/Cargo.toml`, wasm build, frontend bundle; in the dev app a 2-of-3 ceremony issues and revokes a cert.

### P2.2 DMarketOps: submission review queue — **done**
- **Status:** done: new guest `plugins/DMarketOps` (own GitHub repo, commit `74654d9`) owns the `dmarket-ops` mailbox, stores each submission it receives, lists it, and answers a review decision (`published`, `changes_requested`, `rejected`) to the publisher over `dmarket-submissions`. DMarket no longer receives `dmarket-ops` frames. The UI mounts the review queue only; cert requests are the Root ceremony CLI, so `/requests` answers an empty list. Publishing stays in DMarket, which holds the signing key. Verified live: the dev app loads `dmarket-ops` and its `/status` and `/submissions` answer.
- **Was:** todo
- **Upstream:** `4ef9650` (1 060 non-test PHP lines, 12 routes, 4 migrations, 6 tests).
- **Change:** the review queue for submissions sent to this signer, calling DMarket's engine through its extensions. The cert request is created in DMarket My store > Keys and queued Root-side in P2.1, so the Ops cert-request tables are not ported.
- **Tests to port:** the 6 Pest tests minus the cert-request ones.
- **Depends on:** S4.11, S4.12, P2.1.
- **Verify:** guest tests, wasm build, frontend bundle; a submission from a second dev node is reviewed and published.

### P2.3 DLicenseOrg: organization license management (org side) — **done**
- **Status:** done in `plugins/DLicenseOrg` (guest `dlicenseorg`, migration `0001_baseline.sql` with the ten upstream tables). All 17 console routes are ported (`overview`, `profile`, `profile/verify`, `members`, `invites`, `members/:id/decide|offboard`, `requests`, `requests/:id/review`, `batches`, `batches/:id/report-payment`, `pools/order`, `seats/:id/reclaim`, `policies`, `audit`), with the member frames `org-join-request`, `org-license-request`, `org-device-heartbeat` and the DLabs frames `org-verified`, `org-invoice`, `org-activation-receipt`, `org-pool-grant`, `org-batch-status`. The pair test drives both sides through one wasm host: invite → auto-approved member, pooled seat request → `org_approved`, activation receipt → seat, reclaim → `reclaimed`, plus the 422s. `org-register`, `org-activation-batch`, `org-payment-reported` and `org-revoke-request` are sent to the configured DLabs endpoint; without one, a batch or verification is refused (422), never silently accepted.
- **Was:** todo
- **Upstream:** `435b395` (1 644 non-test PHP lines, 17 routes, 1 migration, 2 tests).
- **Change:** member enrollment, activation requests to DLabs, consolidated B2B billing, prepaid seats. It answers the member client of S4.15 over mailbox app `dlicense-org` (`org-join-request`, `org-license-request` in; `org-join-decision`, `org-request-decision`, `org-seat-revoked` out). Port both sides against the same frame shapes and test them together.
- **Depends on:** S4.15.
- **Verify:** guest tests plus the S4.15 pair test; two dev nodes: join, decision, seat revoked.

### P2.4 DMarketGoods: physical goods between peers — **done**
- **Status:** done in `plugins/DMarketGoods` (guest `dmarketgoods`, migration `0001_baseline.sql` with eight tables). All 20 console routes are ported: listings (`GET/POST /listings`, `POST /listings/:id/retire`), follows (`POST /follow`, `DELETE /follow/:id?forget=1`), fan-out search (`POST /search`, `GET /search/:id`), the order lifecycle (`GET /orders`, `GET /orders/:id?reveal_contact=1`, `POST /orders`, `.../contact|report-payment|accept|ship|received|dispute`), receipts (`GET/POST /receipts`, `.../countersign`) and `GET /reputation/:endpointId`. Frames: `dmarket-order` (`listing-order-request|accepted`, `order-contact|shipped|received|dispute`, `payment-reported`, `trade-receipt|countersigned`), mailboxes `dmarket-search` (`search-query|answer`) and the per-seller feed `dmarket-listing` (`sha256("dlabsos-dmarket-seller-v1:"+network+seller)`). PII rules enforced in code: the address is a separate explicit step after `Accepted`, it never appears in a list, only `contact_hash` enters a signed `Shipment`, and contacts are purged 90 days after the order ends. A receipt counts toward the score only after the counterparty countersigns; strangers cap at 0.5 total weight, so no sybil swarm outvotes one trusted contact. Tests: `plugins/DMarketGoods/Tests/goods_test.rs` (verifier, state machine, contact hash, sybil cap) and `goods_listings_orders_and_the_contact_exchange_stay_pii_light` through the wasm host. Verified live: `/api/plugins/dmarket-goods/{listings,orders,receipts}` answer.
- **Divergences:** goods orders live in the package's own table (each Rust package has its own DB, so the shared `dmarket_orders` of upstream does not exist here); the goods state machine allows `submitted → accepted` so the buyer learns the final price plus shipping before paying, which is the order the docs describe; the frontend is the upstream copy.
- **Was:** todo
- **Upstream:** `da1f184` (6 546 non-test PHP lines, 20 routes, 18 commands, 6 migrations, 12 tests). Marked pending upstream; last change 2026-10-24. Re-check it still matches DMarket core before porting.
- **Change:** self-signed listings, follow/search fan-out, encrypted address exchange after `Accepted` only, `TradeReceipt` reputation; rules in `plugins/DMarket/docs/52-marketplace/`. Anything the app store already provides is called through DMarket extensions, never copied.
- **Depends on:** W5 in the roadmap (S4.9 green), S4.3, S4.7.
- **Verify:** guest tests; two dev nodes: listing, follow, order, address exchange after `Accepted`.

## Notes
- Line counts exclude `Tests/`, `vendor/`, `node_modules/` and `dist/`; heads are the shallow clones in `../plugin-upstream/`.
