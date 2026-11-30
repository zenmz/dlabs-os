# Operator Package Consolidation (plan)

From ten DMarket packages to three active ones, so a small team has one place per job; the goods vertical is pending and untouched. Planned, not implemented: the packages named in [`../README.md`](../README.md) are what runs today. Abilities and the seller engine: [`48-seller-abilities-and-payment-profile.md`](48-seller-abilities-and-payment-profile.md). Key and cert design: `docs/10-planning/50-dmarket-single-store-key-and-pin.md` (core).

**Port status (Rust):** this is the target the Rust family follows — only `DMarket`, `DMarket Ops`, `DMarketGovernance` and `DMarketGoods` are ported (see [47-plugin-ports/30-php-exit-roadmap](../../../../docs/10-planning/50-rust-desktop/47-plugin-ports/30-php-exit-roadmap.md)).

## Target set

| Package | Role |
|---|---|
| `DMarket` | Commerce layer (protected): catalog, store, publish, orders and payment confirmation through fulfilment. Carries the seller engine. |
| `DMarket Ops` | Review queue for submissions sent to this signer. Calls the engine in `DMarket`. |
| `DMarketGovernance` | Root trust authority: ceremony, cert issue and revoke, Root share commands, cert request queue, verified badges, revocation. |
| `DMarketGoods` | Physical goods vertical: pending, untouched, not counted here. |

## Mapping from today

| Today | Target |
|---|---|
| `DMarketOrderApproval` | `DMarket`, My store > Orders |
| `DMarketCatalog` | `DMarket`, My store > Products |
| `DMarketReleasePublishing` | `DMarket`, My store > Products |
| `DMarketIssuance`, store half (publish services, license approval, store key commands) | `DMarket` |
| `DMarketIssuance`, Root half (ceremony, certs, Root share commands) | `DMarketGovernance` |
| `DMarketOps`, submission review | `DMarket Ops` |
| `DMarketOps`, cert request queue | the request is created in `DMarket` My store > Keys (public key only); the Root-side queue lives in `DMarketGovernance` |
| `DMarketGovernance` | `DMarketGovernance` (same package; ceremony in the workspace; absorbs the Root half of `DMarketIssuance`) |
| `DMarketReseller`, `DMarketResellerAdmin` | **removed temporarily**; reseller delegation is deferred |
| `DMarketGoods` | unchanged, pending |

## Rules

| Rule | Why |
|---|---|
| `DMarket` carries the seller engine and ships it to every install; it is inert without a `store` key. | One plugin on every node; the key held decides the mode. |
| `DMarketGovernance` is the only package that touches Root; `DMarket` and `DMarket Ops` never hold Root material. | Root acts rarely and needs its own surface. |
| `DMarket Ops` depends on `DMarket`, never the reverse. | `DMarket` is protected and always present. |
| Removed temporarily (`DMarketReseller`, `DMarketResellerAdmin`) | Reseller delegation is deferred to reduce v1 complexity; plugin directories are deleted from the active workspace (historical migrations stay untouched). |
| CLI wrappers over an action the workspace already offers are dropped. Recovery (backup, restore, Root recovery export) and harness commands (`key:issue`, `catalog:catch-up`, `license:catch-up`) stay. | The workspace is the single daily interface; recovery must work when it does not. |
| Anything the app store needs from the goods vertical is built for the app store, not imported from it. | The goods concept is pending. |

## Package map

```mermaid
flowchart LR
    subgraph Now["Today: 10 packages"]
        N1[DMarket]
        N2[DMarketGoods]
        N3[DMarketIssuance]
        N4[DMarketCatalog]
        N5[DMarketReleasePublishing]
        N6[DMarketOps]
        N7[DMarketOrderApproval]
        N8[DMarketGovernance]
        N9[DMarketReseller]
        N10[DMarketResellerAdmin]
    end
    subgraph Target["Target: 3 active + goods pending"]
        T1[DMarket]
        T2["DMarket Ops"]
        T3["DMarketGovernance"]
        T4["DMarketGoods (pending)"]
    end
    N1 --> T1
    N3 -->|store half| T1
    N3 -->|Root half| T3
    N4 --> T1
    N5 --> T1
    N7 --> T1
    N6 --> T2
    N8 --> T3
    N2 --> T4
    N9 -.-> A[("Archive")]
    N10 -.-> A
```

## Cutover

| Aspect | Rule |
|---|---|
| Tables | Only `license_approval_journal` and `dmarket_app_submissions` belong to the engine; no data moves. The four migration files move to `DMarket` verbatim with identical file names, so existing `migrations` rows stay valid and no table is recreated. |
| Code | The store half moves into `App\Plugins\DMarket\...`; the Root half into `DMarketGovernance`. Only `DMarket*` packages reference the old namespace (`DMarketGovernance` and `DMarket Ops` stay; the others are absorbed or archived); core `app/` and `tests/` reference none. |
| Events | The event pair between `DMarket` and the engine (`SubmissionMailReceived`, `LocalSubmissionCreated`) collapses into direct calls. |
| Switch | The old and new listeners would both handle a submission, so `DMarketIssuance` is uninstalled in the same deploy that ships the moved code. `plugin:uninstall` leaves migrations and files. |
| This machine | It runs production on a shared tree: build and test the move in a separate worktree, check `migrate:status` after the pull, then `octane:reload`; no Supervisor restart. |
| Repos | `DMarketIssuance` keeps its own repo and history as the archive; moved code lands in the core repo, which already tracks `DMarket`. |

## Rejected alternatives

| Alternative | Why not |
|---|---|
| Keep one single-function plugin per job | Six operator windows for a small team; two of them share near-identical names. |
| One aggregator dashboard including Root | Root needs a surface separate from daily work. |
| Root ceremony as a tab in the store window | About a dozen components for work done a few times a year. |
| Keep the engine in a headless issuance package installed on demand | A store would need an extra install before it can sell. |
| Orders only in `DMarket Ops` | Splits one order inbox from the buyer's order view, and every store needs it, not only the DLabs signer. |

## Open items

- Whether any engine model stores class names (morph maps, casts) that the namespace move would break.
- Which of the four `DMarketIssuance` migration files, if any, must stay with the Root half.
