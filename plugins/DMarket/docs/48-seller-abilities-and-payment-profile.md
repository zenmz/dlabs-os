# Seller Abilities and Payment Profile (plan)

DMarket as the commerce layer: besides buying, a node can create a store, set payment channels, publish products and offers, and serve orders through to fulfilment. Abilities come from real state, and one "My store" section carries them. Planned, not implemented: today `DMarket` is a buyer storefront whose only publisher feature is submitting an app to a DLabs signer ([`45-publisher-submission.md`](45-publisher-submission.md)). Store identity and trust tiers: [`47-store-identity-trust-tiers-and-submission.md`](47-store-identity-trust-tiers-and-submission.md). Package set: [`46-operator-package-consolidation.md`](46-operator-package-consolidation.md). Key side: `docs/10-planning/50-dmarket-single-store-key-and-pin.md` (core).

**Port status (Rust):** planned, not ported — the seller engine lands with `DMarket` itself (S4.11) and the My store UI with S4.8.

## 1. Scope

| DMarket owns | DMarket does not own |
|---|---|
| Product catalog: signed products and offers, discovery | License verification and gating (`ctx.license`, `RequireLicense`): core |
| Store: `StoreProfile`, `store` key, trust tiers | Key custody (KeyVault): core |
| Publish: product, offer, release; submit to a DLabs signer or publish as own store | Package install (`PluginPackager`): core |
| Recording and confirming payments, then fulfilment: license issued, package delivered | Root, ceremony, verified badges: `DMarketGovernance` |
| Seller-side orders (the `seller` role of `OrderService`) | Money processing: nobody (no gateway, escrow or commission) |
| | The goods vertical: pending, independent of this design |

Core keeps the gate, the vault and the installer because every node needs them without selling.

## 2. Abilities

An ability is derived from state on the node; nothing is stored as a flag.

| Ability | State it needs | Where |
|---|---|---|
| Buy | buyer key | Store, Orders, Licenses |
| Create store | `store` key and a signed `StoreProfile` | My store > Profile |
| Set payments | `store` key | My store > Payments |
| Publish | `store` key and profile; paid offers also need one enabled channel | My store > Products |
| Serve orders | `store` key | My store > Orders |
| Submit to DLabs | signed profile | Submit app |

- The backend resolves the abilities and returns each with its missing requirement; the sidebar follows the result. A locked section explains what is missing.
- Seller routes are inert without a `store` key: they answer with the missing requirement and no signing path is reachable.
- Buyer behavior is unchanged; the buyer key still gates ordering.

```mermaid
flowchart TD
    A[Open My store] --> B{store key exists?}
    B -- no --> C["Create the store key: passphrase + PIN"]
    B -- yes --> D
    C --> D{StoreProfile signed?}
    D -- no --> E[Fill and sign the StoreProfile]
    D -- yes --> F
    E --> F{Payment channels set?}
    F -- no --> G[Set methods and channels]
    F -- "skip: free offers only" --> H
    G --> H["Publish the first product: pick an installed package, price, channels"]
    H --> I[Orders arrive in the inbox]
```

## 3. My store

| Section | Does | Route group |
|---|---|---|
| Profile | view and edit the `StoreProfile` (a higher `store_version`), badge status | `store/profile` |
| Payments | the payment profile | `store/payments` |
| Products | candidates, publish a product, offers (`lifetime` or seller-defined `billing_period_days`) and their versions, withdraw, releases | `store/products` |
| Orders | seller inbox (multi-payment verification, click **Accept** -> auto-fulfill) | `store/orders` |
| Telemetry | Developer Console: `InstallReport` adoption/failures & grouped sanitized `ErrorReport` traces ([`49`](49-store-telemetry-and-error-traces.md)) | `store/telemetry` |
| Keys | create the `store` key (separate from community CA / `p2pd` identity), unlock status, PIN enrollment, `auto_issue_free` key status, passphrase rewrap, cert request (DLabs signer only) | `store/key` |

All sections serve every store, including a DLabs signer. The DLabs signer additionally reviews submissions in `DMarket Ops`.

The DLabs signer's cert request carries the public key only. On the same node it goes straight to the `DMarketGovernance` queue; from another node it travels over the mailbox (the queue's `source` is `local` or `p2p`).

## 4. Payment profile

A seller keeps one local, unsigned payment profile that every offer reuses.

```text
PaymentChannel { id,
  kind: "bank_transfer" | "qris" | "ovo" | "gopay",   // the method
  label, account_name, account_number,
  qris_blob_id,                                        // QRIS image, pinned
  note, enabled }
```

| Rule | Value |
|---|---|
| Method and channel | the method is `kind`; a channel is one account or image under it; several channels per method are allowed |
| Offer | picks a subset of enabled channels; the subset is copied into `VendorOffer.payment_channels` in the canonical shape of `PaymentChannels`, so signer and verifier hash the same bytes |
| Free offer | price 0 carries no channels and skips accept and payment |
| Editing or disabling | never changes a live offer; it reaches buyers through a new offer version with the same `offer_id` |
| Stale offers | the UI marks live offers whose signed channels differ from the profile and offers a republish |
| QRIS image | pinned as a blob while any live offer references it |
| Privacy | channels are public once offered; the UI says so before publish; per-order instructions still travel privately in `OrderAccepted` |

## 5. Publishing

- Candidates, the form source table and the manifest re-read follow [`47`](47-store-identity-trust-tiers-and-submission.md#7-submission-from-installed-packages); the seller types price and tagline.
- One engine, two signer kinds: a community or verified store signs with its `store` key and no cert; the DLabs signer signs with its Root-chained store cert. The key held decides.
- Signing order is `ProductDefinition`, then one `VendorOffer` per price, then `PackageRelease`; the product must verify locally before its offers and release, or ingest quarantines them.
- A product update is a higher `catalog_version`; a withdrawal is an already-expired offer version ([`32`](32-market-catalog-and-discovery.md)).

```mermaid
sequenceDiagram
    participant U as My store > Products
    participant E as Seller engine (DMarket)
    participant M as Mesh
    U->>U: pick a candidate, type price, pick channels
    U->>E: Publish (PIN)
    E->>E: sign ProductDefinition
    E->>E: sign one VendorOffer per price, channels snapshotted
    E->>E: sign PackageRelease over the zip hash
    E->>M: store feed (own store) or global catalog (DLabs store)
```

## 6. Serving orders

```mermaid
sequenceDiagram
    participant B as Buyer
    participant S as My store > Orders
    B->>S: encrypted order (mailbox)
    S->>B: accepted, with the offer's channels
    B->>S: payment reported with proof image
    S->>S: confirm the payment by hand
    S->>S: approve (PIN)
    S->>B: license bundle (mailbox)
    B->>B: pull the release, verify, install
```

- DMarket records and confirms payments; it never moves money.
- The issuer kind of the license follows the key: Root-chained cert for the DLabs signer, store key for other stores.
- The order lifecycle ends at fulfilment: license issued and package delivered.

## 7. Engine placement

| Part | Home |
|---|---|
| Catalog and release publish services, license order approval, submission publisher, store key commands | `DMarket` |
| Gate, vault, installer, order substrate, license stores | core |
| Ceremony, cert issue and revoke, Root share commands, cert request queue | `DMarketGovernance` |

- The protected buyer package ships the store half of the engine to every install.
- `DMarket Ops` calls the engine in `DMarket`; the dependency never runs the other way.
- The move of files, tables and namespaces is in [`46`](46-operator-package-consolidation.md#cutover).

Boundary rules (MUST), each covered by a test:

| Rule | Why |
|---|---|
| Every `store/*` route passes the ability resolver; without a `store` key, or with the key locked, it answers with the missing requirement and has no side effect. | A buyer-only node must expose no signing path. |
| No `DMarket` class references Root share or ceremony classes; a convention test enforces it. | Root material lives only in `DMarketGovernance`. |
| The engine has no boot-time side effect beyond event listeners; its commands register only when running in the console. | Shipping inert code must not change a buyer node's behavior. |
| The restricted shell hides My store; buyer and recovery paths stay. | Restricted shell is recovery only, and selling needs an active core license. Queued orders wait until the license is renewed. |

## Rejected alternatives

| Alternative | Why not |
|---|---|
| Engine stays in a separate package installed on demand from DMarket | A store would need an extra install before it can sell; one plugin per node is the rule. |
| Ability flags stored in settings | They drift from the real state (key removed, profile missing). |
| Channels typed per offer | The same data repeats and offers disagree. |
| Separate windows for catalog, release and orders | Several windows for one job. |
| A payment gateway | DLabs is outside the transaction path; payments are confirmed by hand. |

## Open items

- Per-store feed, follow and trust-graph machinery is built for the app store, not imported from the pending goods vertical.
- Whether any engine model stores class names (morph maps, casts) that a namespace move would break; verify before the move.
