# Store Identity, Trust Tiers, and Submission from Installed Packages (plan)

Who may sell apps and how buyers trust them: a signed `StoreProfile`, three trust tiers, community stores that sell with their own key, and a submission form fed by installed packages. Planned, not implemented: today a publisher submits to a DLabs signer ([`45-publisher-submission.md`](45-publisher-submission.md)). Key and cert side: `docs/10-planning/50-dmarket-single-store-key-and-pin.md` (core). Package set: [`46-operator-package-consolidation.md`](46-operator-package-consolidation.md). Abilities, My store and the payment profile: [`48-seller-abilities-and-payment-profile.md`](48-seller-abilities-and-payment-profile.md). The goods vertical is pending and independent of this design.

**Port status (Rust):** profile, tiers and community trust are `src/store.rs` with `/store-profile` and `/stores`; the verified badge (Root-signed) and per-store feeds are not ported yet.

## 1. Trust tiers

| Tier | Who signs | PHP | Buyer sees |
|---|---|---|---|
| DLabs store | Root-chained store cert | encoded by DLabs at Publish (intent, §8) | reviewed by DLabs; active automatically |
| Verified store | its own store key plus a Root-signed badge | open source | verified identity; active automatically |
| Community store | its own store key | open source | browse-only until the buyer explicitly trusts it |

- The badge asserts that identity was checked, never that code is safe ([`52-marketplace/20-verified-badge.md`](52-marketplace/20-verified-badge.md)).
- Revoking a badge moves a store back to community; installed apps keep running.

## 2. Store identity

The store key signs the `StoreProfile`; the iroh endpoint key is never used (no arbitrary-sign API, [`15-threat-model.md`](15-threat-model.md)).

```text
StoreProfile { schema_version, network_id, object_type: "store_profile",
  store_pubkey,           // identity
  endpoint_id,            // dialable claim, proven operationally
  display_name,           // mutable, not identity
  description, logo_blob_sha256, contact_method,   // no PII in the public object
  store_version, signature }
```

- Append-only and content-addressed; a change is a higher `store_version`, never a delete.
- Valid means "this key published this", not "this is true".
- Registration happens in My store ([`48`](48-seller-abilities-and-payment-profile.md)): it creates the key and a signed profile and grants no selling right by itself.
- The key uses its own `store` role, separate from the goods `merchant` role; identity and reputation do not carry across verticals.

```mermaid
stateDiagram-v2
    [*] --> NoKey
    NoKey --> KeyCreated: generate store key
    KeyCreated --> ProfileSigned: sign StoreProfile
    ProfileSigned --> Listed: followed by buyers on its own feed
    ProfileSigned --> Submitted: sent with a submission to a DLabs signer
    Submitted --> Listed: signer accepts
    Submitted --> Rejected: signer rejects
    Listed --> Verified: identity checked, badge issued
    Verified --> Listed: badge expired or revoked
```

## 3. Verified badge

- A store applies; DLabs checks identity outside the system; Root threshold-signs a `SellerBadgeCert` held by the store's `endpoint_id`. Root acts once per verified store.
- The cert and any revocation spread on the governance feed (gossip plus P2P catch-up into a validated store, no central server). Nodes that receive a revocation stop showing the badge; offline nodes learn at catch-up.
- Identity data never enters the network; only the cert does.

```mermaid
flowchart TD
    A[Store applies with profile] --> B[Identity check outside the system]
    B --> C[Root threshold signs the badge cert]
    C --> D[Governance feed: gossip + catch-up]
    D --> E[Nodes show the badge]
    E --> F{Proven violation?}
    F -- yes --> G[Root signs a revocation]
    G --> H[Feed: nodes stop showing the badge]
```

## 4. Feeds

Community catalogs and profiles travel on per-store feeds the buyer follows, the same shape as per-seller goods feeds ([`52-marketplace/00-listing-and-seller.md`](52-marketplace/00-listing-and-seller.md)); never on the global license feed. The goods link is an analogy: the goods vertical is pending, so the feed, follow and trust-graph machinery is built for the app store, not imported from it.

- The DLabs store keeps the global catalog.
- Objects from stores the buyer does not follow are not stored; search answers go to the ephemeral, quota-limited results table.
- Per-store limits apply at ingest.
- Following lets a buyer browse; it does not trust the store.

## 5. Trust and install guard

A community store's products can be installed and its licenses activated only after the buyer trusts it.

- The trust confirmation shows the store fingerprint (`store_pubkey`), the package's SDK permissions, and how the three tiers differ.
- Display rule (MUST), plain language, before the confirmation: this app runs with full access to your data and files; DLabs has not reviewed its code; install only from publishers you know.
- The badge label says "verified identity", never "safe", "trusted" or "official". A community store never carries a cue resembling the badge.
- Plugins run same-origin without a sandbox, so trust is a decision about the publisher's code, not only its identity.

```mermaid
flowchart TD
    A[Buyer finds a store] --> B{Tier}
    B -- "DLabs or Verified" --> G[Order and install]
    B -- Community --> C[Browse only]
    C --> D[Buyer opens the trust confirmation]
    D --> E{Trust this store?}
    E -- no --> C
    E -- yes --> G
    G --> H[Verify hash and store-key signature]
    H --> I[Show SDK permissions, then install]
```

## 6. Product identity

- Internal key is `(store_pubkey, product_id)`; buyers see the plain name with the store beside it.
- Product ids used by DLabs-store products are reserved; a community product claiming one is rejected at ingest. This is deterministic because the DLabs catalog is rooted in the baked policy.
- Two stores with the same slug cannot both install: `PluginPackager` refuses to overwrite a folder holding a different package.
- Who may update a published product is decided by `store_pubkey`; the mailbox sender must equal the profile `endpoint_id`, and a rotated endpoint is a new signed profile version.

## 7. Submission from installed packages

The form lists packages installed on the publishing node and reads their `manifest.json`.

| Field | Source |
|---|---|
| `product_id` | manifest kind and `slug` |
| Name, description, version, icon, permissions | manifest |
| Category | manifest `category` when it is in the storefront vocabulary, otherwise asked |
| Publisher | the `StoreProfile` |
| Tagline, annual and lifetime price | typed, remembered per product |
| Target signer | configured default |

```mermaid
flowchart TD
    A[Installed plugins and widgets] --> B{protected?}
    B -- yes --> X1[hidden]
    B -- no --> C{has a stored store release?}
    C -- yes --> X2[hidden: not authored here]
    C -- no --> D{this version already published?}
    D -- yes --> X3[shown disabled: bump the version]
    D -- no --> OK[candidate]
```

- `plugin:pack` or `widget:pack` runs on submit; no zip is uploaded by hand. The sha256 comes from the produced zip.
- Manifest-derived fields cannot be edited in the form or the review; they change in the manifest.
- The signer re-reads `manifest.json` from the pulled zip and rejects a submission whose declared fields differ. The publisher payload is never trusted for them.
- Transport is unchanged: pinned blob plus mailbox, sender-scoped intake, status reply.

```mermaid
sequenceDiagram
    participant P as Publisher node
    participant S as Signer node
    participant B as Buyers
    P->>P: pick a candidate, read manifest, run pack, hash the zip
    P->>P: type tagline, category, prices
    P->>S: blob pin + mailbox submission (store_pubkey, sha256)
    S->>S: sender-scoped intake, pull blob, re-hash
    S->>S: re-read manifest from the zip, reject mismatches
    S->>S: reviewer reads the source, Publish with PIN
    S->>B: ProductDefinition, VendorOffers, PackageRelease
    S->>P: status reply (published or rejected + note)
```

Purchase and install:

```mermaid
sequenceDiagram
    participant B as Buyer
    participant O as Seller node
    participant M as Mesh
    B->>M: read the catalog, StoreProfile hash-checked
    B->>O: encrypted OrderRequest via mailbox (Submitted)
    alt Free offer (amount = 0)
        O->>B: auto-issue LicenseBundle via auto_issue_free (Accepted)
    else Paid offer (amount > 0)
        B->>O: PaymentReported #1..N (using offer payment_channels)
        O->>O: verify payment(s) manually, click Accept (Accepted)
        O->>B: auto-issue LicenseBundle via mailbox
    end
    B->>M: pull the release blob
    B->>B: verify hash, signature and cert or store key, then install
    B->>O: mandatory InstallReport (Delivered) + ErrorReport (sanitized)
```

## 8. DLabs-tier encoding (intent only)

A package submitted to DLabs is reviewed as readable source; encoding its PHP at Publish is the intended benefit of that tier. Community and Verified stores ship open source. The loader integration stays locked in `.dlabs/php-source-loader/docs/90-roadmap-locked.md`; this section records intent, not a decision to build.

Limits that hold when it is built:

- Deterrence at ionCube level, not DRM; license enforcement stays in `ctx.license`.
- One shared marketplace key is embedded in the standard loader; per-product keys need the locked key broker.
- PHP only; the built frontend bundle stays readable.
- Core `dlabsos-core` encoding candidates: `crates/dlabs-licensing/`, `crates/dlabs-keyvault/`, `app/Commerce/`, `app/AgentMesh/`, `app/Mcp/`, `app/Sdk/`, `app/Services/`, `app/Support/` (plus PHP logic in DLabs-tier plugins); `config/`, `database/migrations/`, `routes/`, `bootstrap/`, `lang/`, and `tests/` stay plain PHP.
- Buyers cannot audit DLabs-encoded code and rely on DLabs review.
- The loader must be present before install; otherwise a package is licensed and installed but cannot run. `PackagePlatform` scopes a release to the platforms whose loader exists.
- `PackageRelease` signs the hash of the encoded zip; the reviewed-source hash may need to travel with it.

## Rejected alternatives

| Alternative | Why not |
|---|---|
| Sign store objects with the iroh endpoint key | The private key lives only in the Rust daemon; no arbitrary-sign API exists. |
| Community catalogs on the global license feed | Publish-point spam control is impossible; filtering belongs to the receiver. |
| Global first-seen product names | The owner would differ per node; the composite key removes the ambiguity. |
| A store without a Root chain selling through a delegated reseller cert | Needs a cert per store; self-signed stores with buyer-chosen trust avoid a Root act per store. |
| Following a store implies trusting it | A follow would open the door to the store's code and licenses. |

## Open items

- Lifting the per-store feed, follow and trust-graph machinery out of the goods code base while that vertical is pending.
- "Installed from a store" is derived from stored release rows; there is no explicit installed-from field.
- The 2-of-3 Root threshold per verified badge.
- Keeping the reviewed-source hash next to the encoded release hash.
