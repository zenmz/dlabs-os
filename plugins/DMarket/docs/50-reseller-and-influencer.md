# Reseller and influencer partnerships

Requirements for the reseller and influencer mode, summarized from the upstream SRS (`plugins/DMarket/docs/srs/dmarket-reseller/` in the Laravel repo, commit `0405567`, fixed by `bd3c751`). Read this before porting workplan task S4.16 (`docs/10-planning/50-rust-desktop/46-upstream-sync/40-dmarket.md`). Nothing here is implemented in Rust yet.

## Scope

A DMarket user proposes a partnership to any store (community or verified) or to DLabs directly, as a `reseller` or an `influencer`. The store reviews it by hand (approve, reject, counter-offer) or approves it automatically by policy. Commission is a percentage or a fixed amount. A store-level agreement needs no root 2-of-3 ceremony per partner. A DLabs root-chained reseller stays bound by the license quota verifier (`crates/dlabs-licensing`).

## Terms

| Term | Meaning |
|---|---|
| `ResellerAgreement` | One partnership between a reseller/influencer and a store or DLabs: `role`, `settlement_mode`, commission (`percent` or `fixed`), `dynamic_quota`. |
| `dynamic_quota` | Activation limit set and changed by the store at any time: `null` = no fixed limit (agreement-based), or an integer. |
| `free_grant` | Influencer or promo distribution with no up-front quota purchase and a bill of 0. |

## Settlement modes

| Mode | Rule |
|---|---|
| `prepaid` | The reseller holds quota up front: `ResellerCert` plus `QuotaTopup` with DLabs, or `dynamic_quota` with a store. |
| `consignment` | Sell first, settle later; commission is computed per sale and the sale stays `pending` until the store settles it. |
| `free_grant` | Free distribution right: `gross_amount_minor = 0`, `settlement_status = free_grant`. |

## Functional requirements

**FR-1 Apply with manual review or auto-approve.** A user applies from the store page (`StoreDetail.svelte` → "Become reseller").
- Without `auto_approve`, the agreement becomes `pending_store`.
- With `open_for_reseller = true` and `auto_approve = true`, the store's ingest of the application makes it `active` on the store's default terms and sends `reseller-decision` back.

**FR-2 Two-way commission negotiation.** The applicant proposes a commission; the store approves or counters.
- A counter (`decision = counter`, new `commission_value`) sets the status to `counter_offered` and updates the commission.
- The reseller accepting a `counter_offered` agreement makes it `active` and confirms to the store.

**FR-3 Free grant, consignment and prepaid.**
- `free_grant`: recording a sale or grant gives `reseller_share_minor = 0`, `store_share_minor = 0`, `settlement_status = free_grant`.
- `consignment`, `percent` 20, sale of `100000`: `reseller_share_minor = 20000`, `store_share_minor = 80000`, `settlement_status = pending`.

**FR-4 Dynamic quota and sales record.**
- `dynamic_quota = null`: repeated sales are never blocked by quota; `used_quota` still counts up.
- `dynamic_quota = 2` and `used_quota = 2`: the next sale is refused with a quota-exhausted error.
- The store changing the quota to 10 stores it and sends `reseller-quota-update` to the reseller.

**NFR-1 Mailbox isolation and store authorization.** Every application, negotiation, quota update and sale record travels over the encrypted P2P mailbox `dmarket-reseller`. The local HTTP routes accept only requests from the workspace origin (`crates/dlabs-http/src/origin.rs`; upstream `browser.origin`).

## Interfaces

- **UI:** `StoreDetail.svelte` ("Become reseller"), `BecomeResellerDialog.svelte`, `ResellerPage.svelte` (tabs "My partnerships" and "Manage store resellers").
- **HTTP** under the package API (`reseller/`): `GET overview`, `POST apply`, `POST agreements/{id}/accept-counter`, `POST agreements/{id}/issue`, `POST store/policy`, `POST store/agreements/{id}/review`, `POST store/agreements/{id}/quota`, `POST store/sales/{id}/settle`.
- **Mailbox** `app = "dmarket-reseller"`: `reseller-apply`, `reseller-decision`, `reseller-counter-accept`, `reseller-quota-update`, `reseller-sale-request`, `reseller-sale-fulfilled`, `reseller-sale-settled`.

```mermaid
flowchart LR
    U["Applicant (StoreDetail)"] -->|reseller-apply| M["P2P mailbox dmarket-reseller"]
    M --> S["Store / DLabs"]
    S -->|"reseller-decision (auto, manual, counter)"| M
    S -->|reseller-quota-update| M
    U -->|reseller-sale-request| M
```

## Limits

- A store-level agreement carries no `ResellerCert` and no ceremony. Only a DLabs root-chained reseller holds a `ResellerCert`, whose `reseller_agreement_hash` commits to the legal agreement text ([55-policy-and-operations](55-policy-and-operations.md)).
- The upstream SRS lists five mailbox messages; `reseller-sale-fulfilled` and `reseller-sale-settled` come from `ResellerTopic` in the upstream code, which is the behavior to port.
