# What remains — DMarket

The order of work is owned by [30-php-exit-roadmap](../../../docs/10-planning/50-rust-desktop/47-plugin-ports/30-php-exit-roadmap.md),
not by this file. This is the package's own scoreboard: what runs, what is still open, and how it is verified.
Gates: [`60-operational-gates.md`](60-operational-gates.md). Behavior: [`README.md`](README.md).

## Runs today

| Area | Where | Evidence |
|---|---|---|
| Signed catalog, offers, offer versions, withdrawal | `src/catalog.rs`, `src/publish.rs` | `dmarket_plugin_test.rs` |
| Buyer + seller storefront, store profile and trust tiers | `src/store.rs`, `src/routes.rs` | profile/directory test |
| Orders: submit, accept, report payment, approve, free offers | `src/order.rs` | order lifecycle tests |
| License delivery, install, license center | `src/delivery.rs`, `src/order.rs` | bundle + install tests |
| Publisher submission and the Ops review queue | `src/submission.rs`, `plugins/DMarketOps` | submission tests |
| Telemetry and real buyer ratings | `src/telemetry.rs` | telemetry tests |
| Member organization mode | `src/org.rs` | org client test |
| Reseller / influencer agreements | `src/reseller.rs` | reseller test |
| Store modes: directory, profile gate | S4.14 (done) | profile gate test |

## Open

| # | Item | Why it is open | Verify |
|---|---|---|---|
| 1 | Multi-host E2E run | The harness exists ([`90-e2e-harness.md`](90-e2e-harness.md)); it needs two Docker hosts and has not been run there yet | `harness/e2e.sh up --fresh && … run` |
| 2 | Automatic authority-chain catch-up | Certs replicate by file (`license certs-export/import`); the P2P license-forest feed is not ported | a third node catches up without a file |
| 3 | Signed storefront `assets` from a package | The seller form takes JSON, not a zip, so images are specified by blob id; product assets are covered only in tests | publish a package and see its banner at a buyer |
| 4 | Honest storefront metadata | Cards default to 5 stars when a product has no rating; see `pending-work.yml` | rating shows only when signed ratings exist |
| 5 | Payment proof at rest | Proof images sit unencrypted in the buyer's blob store; anyone who learns the sha256 can pull them | encrypted proof, or a scoped pull |
| 6 | Physical goods vertical | `DMarketGoods` is ported last (W6) | two nodes: listing → order → address exchange |
| 7 | Governance UI | Root shares and certs are CLI-only by decision; no proposal/signature UI | owner decision, not a gap in the protocol |

## Not planned here

- Money movement, escrow, commission payout: payment stays manual and the seller confirms by hand.
- Reseller delegation of *identity* (the removed upstream `DMarketReseller`/`DMarketResellerAdmin` repos): the
  store-level agreement is `src/reseller.rs`; per-agreement certs are issued by the Root ceremony when needed.
