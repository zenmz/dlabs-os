# DMarket — Overview, Roles, and Scope

License vertical: what DMarket is, local modes, component map, v1 scope. For overall positioning and goods see [`02-ecosystem-concept.md`](02-ecosystem-concept.md).

## What DMarket is

A DLabsOS plugin that shows the signed catalog, sends orders to an admin/reseller over P2P, helps them verify manual transfers and issue licenses, shows license status on the buyer device, receives/verifies/installs publisher-signed artifacts, and manages reseller delegation, quota, top-up, revoke, and device migration. It does **not** process money; the operator presses **Approve** manually.

## Packaging

Protected system plugin: shipped with core, free, available in the restricted shell, not uninstallable via DSystem (else users could delete the only license-recovery UI). Only the storefront is in core's built-in set; publisher administration packages are separate ([`../README.md`](../README.md)) to keep end-user install weight small.

## One plugin, three local modes

Every DLabsOS installs the same plugin and stays single-user; the cert held decides the mode:

| Mode | Who | Capabilities |
|---|---|---|
| **Admin** | `OperationalSignerCert` holder | Manage catalog, approve any order, top-up/revoke resellers, request root operations. |
| **Reseller** | `ResellerCert` holder | Approve orders within delegated products, terms, quota. |
| **Buyer** | No issuer cert | Browse catalog, order, receive/view/migrate licenses. |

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
