# DMarket — Overview, Roles, and Scope

License vertical: what DMarket is, local modes, component map, v1 scope. For overall positioning and goods see [`02-ecosystem-concept.md`](02-ecosystem-concept.md).

## What DMarket is

A DLabsOS plugin that shows the signed catalog, sends orders to an admin/reseller over P2P, helps them verify manual transfers and issue licenses, shows license status on the buyer device, receives/verifies/installs publisher-signed artifacts, and manages reseller delegation, quota, top-up, revoke, and device migration. It does **not** process money; the operator presses **Approve** manually.

## Commerce scope

DMarket is the commerce layer: the product catalog, the store (identity and trust tiers), publishing of products, offers and releases, and recording and confirming payments through to fulfilment (license issued, package delivered). It never processes money — no gateway, escrow or commission; the seller confirms each payment by hand. License verification and gating, key custody and package install stay in core. Root shares, the ceremony and cert issue/revoke are `dlabs-server license ...` (the governance UI is not ported): [`30-php-exit-roadmap.md`](../../../docs/10-planning/50-rust-desktop/47-plugin-ports/30-php-exit-roadmap.md). Detail: [`48-seller-abilities-and-payment-profile.md`](48-seller-abilities-and-payment-profile.md).

## Packaging

Protected system plugin: shipped with core, free, available in the restricted shell, not uninstallable via DSystem (else users could delete the only license-recovery UI). Only the storefront is in core's built-in set; publisher administration packages are separate ([`../README.md`](../README.md)) to keep end-user install weight small.

## One plugin, three local modes

Every DLabsOS installs the same plugin and stays single-user; the cert held decides the mode:

| Mode | Who | Capabilities |
|---|---|---|
| **DLabs signer / Ops** | `OperationalSignerCert` + `DMarket Ops` | Review submitted packages, sign `PackageRelease` and catalog objects, answer a submission. |
| **Store / seller** | `store` key + `StoreProfile` | Set prices, subscription terms and `payment_channels`; publish products/offers/releases; verify payments manually and approve, which issues the license; read telemetry. |
| **Reseller / influencer** | Agreement with a store (`dmarket-reseller`) | Sell within a dynamic quota, with percent or fixed commission; counter-offers are negotiated; free grants settle at zero. |
| **Buyer** | Buyer key | Browse, order, pay manually, receive/view/renew/migrate licenses, emit telemetry. |

One instance may hold several roles; the UI separates workspaces per mode. A separate website was rejected: DMarket is one plugin on every node.

## Component map

```mermaid
flowchart TB
    Root["Root Council M-of-N<br/>cold governance keys"]
    Ops["Operational Admin Signer<br/>hot + machine-bound"]
    Reseller["Reseller Signer<br/>hot + machine-bound"]
    Buyer["Buyer Device<br/>iroh node pubkey"]
    Catalog["Signed Catalog<br/>validated MarketStore"]
    Package["Signed PackageRelease<br/>P2P blob / mirror"]
    Orders["Encrypted Order/Delivery<br/>P2P direct + relay"]
    Ledger["License Forest<br/>validated LicenseStore"]
    Kernel["Kernel ctx.license<br/>local verifier/cache"]

    Root -->|OperationalSignerCert| Ops
    Root -->|ResellerCert| Reseller
    Catalog --> Buyer
    Package --> Buyer
    Buyer -->|order| Orders
    Orders --> Ops
    Orders --> Reseller
    Ops -->|signed issue/renew/migrate| Ledger
    Reseller -->|signed issue/renew/migrate| Ledger
    Ledger --> Kernel
    Kernel -->|entitlement| Buyer
```

## What this is not

- Not a blockchain/token, payment gateway, escrow, invoice/tax engine, or always-online license server.
- Not hard DRM against root/debugger access; not source protection (see `.dlabs/php-source-loader/`).
- Not anonymous: buyer/vendor dial each other by key; marketplace listings are bound to a dialable endpoint identity ([`52-marketplace/00-listing-and-seller.md`](52-marketplace/00-listing-and-seller.md)).

## Scope v1

**In:** lifetime core license; lifetime/subscription plugin/widget license; Root M-of-N + operational signer + reseller delegation; reseller quota/top-up/revoke; signed catalog; P2P order + manual payment + manual approve; issue/renew/revoke/migrate; per-issuer ledger forest over P2P; offline verification and gating via `ctx.license`; key wrapping with machine-id + passphrase; signed package release + artifact delivery/install.

**Out:** payment gateway (crypto/fiat); automatic refund; floating/concurrent-seat license; one license on many devices; public web storefront; anonymous reseller/buyer; HSM/TPM/Secure Enclave; anti-tamper/anti-debug/anti-clock-rollback.

## Design properties

| Property | Guarantee |
|---|---|
| Verification without central server | Certs + ledger stored locally and verified against the baked-in root set. |
| One license, one device | `node_pubkey` is inside the signed entitlement. |
| Reseller cannot sell anything | Product scope, kind, max term, expiry, quota are in `ResellerCert`. |
| Leaked reseller key is not unlimited | Quota + monotonic counter + revoke + fork detection. |
| Multi-issuer works in parallel | Each appends to its own chain; no global index contention. |
| Root compromise is not a lost laptop | Cold root M-of-N; daily laptop only holds the operational signer. |
| Revoke does not erase history | Immutable events; effective state is materialized from valid events. |
| CRDT conflicts do not decide licenses | Content-addressed immutable keys; canonicality from signature/domain rules. |
| Reseller cannot inject a package | Artifact must match hash + signature of a separate release signer. |
