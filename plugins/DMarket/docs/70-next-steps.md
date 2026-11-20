# Next Steps — DMarket & Licensing Implementation Order

Unfinished phases with exit criteria. What runs: `docs/00-reference/60-licensing/README.md`; gates: [`60-operational-gates.md`](60-operational-gates.md). Track A (license) first, Track B (marketplace) after.

## Phase 5 — Runtime enforcement

Truly remaining: turn on `core_gate` (still `false` in `config/licensing.php`) and attach `RequireLicense` to production routes — the middleware is not yet on any production route.

**Exit:** G7 passes before any real premium package is marked `required`.

## Phase 6 — DMarket buyer mode

Remaining scope:

- **seller selection/contact** — buyers still pick `seller-endpoint-id` manually via CLI; no UI path to choose a seller.
- **migrate request** — license center exists, the migration request does not.

**Exit:** end-to-end buyer journey without admin UI succeeds.

## Phase 7 — DMarket admin/reseller mode

Admin UI is separate plugins (`DMarketGovernance`/`DMarketCatalog`/`DMarketOrderApproval`/`DMarketResellerAdmin`/`DMarketReleasePublishing`/`DMarketOps`); map each unbuilt feature to its plugin.

- hot-key unlock/status; payment verification notes/proof; catalog/offer publish; reseller cert/top-up/revoke/cascade console; quota/fork/velocity monitoring; root ceremony request/export/import UI (root signing stays separate);
- key registration inbox over P2P in `DMarketOps`: the "Request" phase is a local form; `dmarket_ops_signing_requests.source` (`local`/`p2p`) is the hook. The holder sends PUBKEY ONLY via `ctx.p2p.mailbox` (`docs/00-reference/60-licensing/10-trust-chain.md` §"Distribusi pubkey operational/reseller signer via P2P").

**Deliberate debt:** `OrderService::accept()` has no cert guard; the shared layer takes `SigningKey`, not `cert_id`, to keep license semantics out of the goods path. Worst case is a wrongly signed `OrderAccepted`, not an issued license.

**Insecure still on:** the `DMarketOps` "Issue" phase sends the root passphrase over HTTP, gated by `LICENSING_INSECURE_UI_BOOTSTRAP` (prototype). "Request" never touches root.

**Exit:** full G6 + role/capability authorization tests pass.

## Phase 8 — Package release & delivery

Delivery stops at verified + stored (hash + signature + cert, content-addressed); no self-update of the running DLabsOS. Remaining scope: none; revocation is enforced from the public feed (`docs/00-reference/60-licensing/20-license-chain.md` §"Pencabutan ditegakkan dari feed publik", `30-delivery-and-runtime.md`). Kernel limit: **64 MB** per blob (`MAX_BLOB`), no resume.

**Exit:** G7b passes; resellers/mirrors cannot inject different bytes.

## Phase 10 — Closed pilot

Real root 2-of-3; one operational admin; two resellers with small quota; buyers on macOS/Windows/Linux; small manual payments; offline/reinstall/migrate/revoke/fork drills; security and usability audit.

**Exit:** G8 passes without critical/high findings and without ledger exceptions that cannot be reconciled.

## Phase 11 — Commercial readiness

Final Terms/EULA/privacy/reseller agreement; refund, migration, support, sunset, incident policy; accounting export + invoice/tax workflow; retention/purge/legal-hold; buyer terms/license-backup export.

**Exit:** G9 passes. Real sales are FORBIDDEN before this phase completes.

---

# Track B — Marketplace Vertical (physical goods)

Design: [`52-marketplace/README.md`](52-marketplace/README.md).

## Verified badge

- product `dmarket-verified-seller` in the license catalog;
- `SellerBadgeCert` via the existing `CertIssuanceCeremony`;
- revocation via the existing revocation path;
- written check/revocation policy ([`55-policy-and-operations.md`](55-policy-and-operations.md)) — **gate before the first badge is sold**.

**Exit:** badge issued, spread, verified by other nodes, and revocation actually removes it from display.

---

## Deferred after v1

Payment gateway/escrow/refund automation; floating/concurrent-seat/multi-device license; trusted time service; Secure Enclave/TPM/FIDO key; public web storefront; automatic tax/invoice accounting; permissionless reseller discovery; anti-debug/anti-tamper DRM; entitlement-bound source-decryption key delivery.
