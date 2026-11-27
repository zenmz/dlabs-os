# Plugin ports: DMarket family (P2)

The operator, reseller, organization and goods packages around DMarket. Every one of them imports DMarket or DMarketIssuance PHP classes directly, so none can start before DMarket core reaches S4.11 in [46-upstream-sync/40-dmarket](../46-upstream-sync/40-dmarket.md). Rules, layout and order: [README](README.md).

## Shared rules for this group

- **No shared PHP classes in Rust.** Each guest is its own WASM component. What a package used from `App\Plugins\DMarket\...` or `App\Plugins\DMarketIssuance\...` becomes either an extension the owner exposes (`.extension(..)`, called with `packages.call-package`) or pure logic copied into a small crate only when it is a verifier that must stay byte-identical (payload canonicalization, hash, signature checks).
- **Signing stays in core.** Certificates, licenses and keys go through `crates/dlabs-licensing` and `crates/dlabs-keyvault` hostcalls (`licensing`, `keyvault`); a guest never holds a raw private key.
- **Hash compatibility.** New signed fields stay out of the payload when `None` (same rule as S4.x), or stored v1 objects change hash.
- **Order inside the group:** P2.1 DMarketIssuance → P2.2 DMarketGovernance → P2.3 DMarketOps → P2.4-P2.8 (independent of each other) → P2.9 DLicenseOrg → P2.10 DMarketGoods.

### P2.1 DMarketIssuance — headless issuance engine
- **Status:** todo
- **Upstream:** `5abaff4`. 6 763 PHP lines, no routes, 21 console commands (root ceremony, cert issue/revoke, license issue/renew/migrate), 4 migrations (license approval journal, collected signatures, app submissions, publisher scope), 22 tests.
- **Rust target:** `plugins/DMarketIssuance/{src,server/migrations}`; no frontend.
- **Change:** each artisan command becomes an extension the operator panels call (`issuance.*`), backed by `licensing`/`keyvault` hostcalls; the journal and submissions tables move into the guest DB.
- **Tests to port:** the 22 Pest tests.
- **Depends on:** S4.1-S4.11 (DMarket core), P0.1.
- **Verify:** `cargo test --manifest-path plugins/DMarketIssuance/Cargo.toml`, wasm build.

### P2.2 DMarketGovernance — Root Council 2-of-3 panel
- **Status:** todo
- **Upstream:** `a58271b`. 3 367 PHP lines, 9 routes, 9 commands, 16 tests, no migrations.
- **Change:** RootPolicy bootstrap and ceremony draft/sign/apply (cert-issue, cert-revoke, cascade-revoke) over P2.1 extensions; the collected signatures stay in P2.1's journal.
- **Tests to port:** the 16 Pest tests.
- **Depends on:** P2.1.
- **Verify:** guest tests, wasm build, frontend bundle.

### P2.3 DMarketOps — two-phase signing-request queue
- **Status:** todo
- **Upstream:** `4ef9650`. 2 043 PHP lines, 12 routes, 4 migrations (signing requests, holder pubkey, cert fields, org tables), 6 tests.
- **Change:** submit → queue → issue for operational-signer, reseller and release-signer certs; validation follows `Issuance\CertFieldSpec` (DMarket README decisions); issuing calls P2.1 and P2.2.
- **Tests to port:** the 6 Pest tests.
- **Depends on:** P2.1, P2.2.
- **Verify:** guest tests, wasm build, frontend bundle.

### P2.4 DMarketCatalog — publish ProductDefinition and VendorOffer
- **Status:** todo
- **Upstream:** `cfd461e`. 652 PHP lines, 8 routes, 2 tests.
- **Change:** signed catalog objects through `licensing` hostcalls; published into the DMarket catalog through a DMarket extension (S4.1 store).
- **Depends on:** P2.1, S4.1.

### P2.5 DMarketOrderApproval — accept orders and issue licenses
- **Status:** todo
- **Upstream:** `75a8316`. 634 PHP lines, 8 routes, 2 tests.
- **Change:** reads the DMarket order inbox (S4.3, S4.7 frames) and approves through P2.1.
- **Depends on:** P2.1, S4.7.

### P2.6 DMarketReleasePublishing — publish/withdraw signed PackageRelease
- **Status:** todo
- **Upstream:** `05f5785`. 730 PHP lines, 8 routes, 2 tests.
- **Change:** artifact signing through the release-signer key in `keyvault`; publication through the DMarket release extension.
- **Depends on:** P2.1, S4.11.

### P2.7 DMarketReseller — portal for ResellerCert holders
- **Status:** todo
- **Upstream:** `c89b444`. 1 144 PHP lines, 14 routes, 2 tests.
- **Change:** publish offers, order inbox, quota, customers and licenses under the reseller cert. Distinct from the store-level reseller mode of S4.16 (that one needs no cert); share no tables with it.
- **Depends on:** P2.1, S4.6.

### P2.8 DMarketResellerAdmin — quota top-up and cascade revoke
- **Status:** todo
- **Upstream:** `a64160b`. 869 PHP lines, 5 routes, 2 commands, 4 tests.
- **Depends on:** P2.1, P2.2.

### P2.9 DLicenseOrg — organization license management (org side)
- **Status:** todo
- **Upstream:** `435b395`. 1 850 PHP lines, 17 routes, 1 migration (org tables), 2 tests.
- **Change:** member enrollment, activation requests to DLabs, consolidated B2B billing, prepaid seats. It answers the member client of S4.15 over mailbox app `dlicense-org` (`org-join-request`, `org-license-request` in; `org-join-decision`, `org-request-decision`, `org-seat-revoked` out). Port both sides against the same frame shapes and test them together.
- **Depends on:** S4.15, P2.1.

### P2.10 DMarketGoods — physical goods between peers
- **Status:** todo
- **Upstream:** `da1f184`. 8 722 PHP lines, 20 routes, 18 commands, 6 migrations (listings, merchant follows, search queries/results, order contacts, trade receipts), 12 tests. Last upstream change 2026-10-24; re-check it still matches DMarket core before porting.
- **Change:** self-signed listings, follow/search fan-out, encrypted address exchange after `Accepted` only, `TradeReceipt` reputation — rules in `plugins/DMarket/docs/52-marketplace/`.
- **Depends on:** S4.3, S4.7, P0.1.

## Notes
- Line counts exclude `vendor/`, `node_modules/` and `dist/`; heads are the shallow clones in `../plugin-upstream/`.
- Upstream doc `46-operator-package-consolidation.md` (S4.10) plans to merge some operator panels. Read it before P2.4-P2.8: a panel it folds into DMarketOps is ported there, not as its own package.
