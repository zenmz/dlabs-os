# Package release, delivery and install

`PackageRelease` signing, delivery after approval, mirrors, install safety. Runtime gating is in [`31-runtime-enforcement.md`](31-runtime-enforcement.md). Flow detail: [`plugins/DMarket/docs/40-package-delivery.md`](../../../plugins/DMarket/docs/40-package-delivery.md).

## Scope

- Core exists at install; no core updater. Premium plugins/widgets ship as `plugin:pack` / `widget:pack` artifacts; any mirror may carry them, but only a publisher-signed release installs.
- Delivery code belongs to package `DMarket` (`ArtifactFetcher`, `ArtifactVerifier`, `ArtifactInspector`, `MirrorDirectory`, `PackageDeliveryService`, `PackageInstaller`), not the core gate. Core guarantees one thing: **arrived bytes never suffice to use a package**; without a valid entitlement an installed package stays inert.

## `PackageRelease`

```text
PackageRelease { schema_version, network_id, release_id,
  product_id: "plugin:{slug}" | "widget:{slug}",
  package_version, artifact_sha256, artifact_size,
  artifact_format: "dlabsos-plugin-zip" | "dlabsos-widget-zip",
  platform: "any" | "darwin-arm64" | "windows-x64" | "linux-x64",
  compatibility: { min_kernel, max_kernel | null }, manifest_sha256,
  source_protection: "none" | "dlabs-php-loader-v1",
  published_at, release_signer_cert_id, signature }
```

Metadata goes into content-addressed `MarketStore`. A release is never deleted; a bad one gets `PackageWithdrawal{release_id, reason, signature}`.

## Key separation

The release key is separate from the license issuers, so a goods seller cannot forge release integrity.

- Root issues `ReleaseSignerCert` ([`10-trust-chain.md`](10-trust-chain.md#certs)). The key differs from root, operational seller, reseller, CI transport and P2P endpoint keys.
- A reseller only relays metadata + bytes; changing hash/version breaks the signature.
- Signing is manual after build reproducibility/hash review; CI signing waits until the secret boundary matures.

## Delivery after approve

1. Seller picks the newest compatible release and sends the `LicenseBundle` by mailbox.
2. Buyer **pulls** the artifact over P2P blob and stores it content-addressed.
3. DMarket verifies `sha256`, release signature/cert, manifest hash, product id, platform, compatibility.
4. Buyer confirms; DSystem/package installer runs the install transaction.

- Large artifacts are not parked in the relay message store; if the vendor is offline, delivery resumes when a source peer is online.
- Order completes once the license arrives; bytes are tracked in `dmarket_orders.fulfillment_json` (key `package`) with no new order status.
- Stored at `storage/app/dmarket/artifacts/{sha256}.zip`; file name is always the hash of its bytes; sha256/size/manifest_hash are computed **server-side**, never from client claims.

### Retry and limits

- `retryable` failures (seller unreachable, 15 s dial timeout) back off 60 s then 300 s and recover on their own.
- Artifacts above `MAX_BLOB` (64 MB, no resume) are **rejected at publish**, else they could be signed and broadcast yet never pullable.
- A `pending` note is written to `fulfillment_json` **before** the pull; SQLite `busy_timeout` is 30 s so a dying process leaves a trace, not a `database is locked` dead job.

## Mirrors

- Admin/reseller must keep the artifacts they sell; buyers may opt in as mirror cache. Discovery advertises only `(artifact_sha256, size)`.
- Any HTTPS/manual file/P2P mirror works; bytes are untrusted until hash + signature verify. Installed product + license keep working if all mirrors are offline.
- No permanent decentralized availability promise; at least two mirrors per active release is an operational gate for the closed pilot.

## License vs install

- Package may be prefetched before purchase; runtime stays gated. License without package is valid but unusable.
- Package without license installs only if trial policy allows; otherwise the loader shows `LicenseGate`.
- Upgrades need no new license while `product_id` is the same and the entitlement is active. Manifest product id must equal `PackageRelease` and entitlement.

## Install safety

- Zip path traversal/symlink escape rejected; staging + atomic rename/rollback; existing version backed up per installer policy.
- Provision scripts are shown as privileged and run only after signature verify.
- `compat.min_kernel/max_kernel` checked before touching the filesystem.
- `PackageWithdrawal` blocks new installs; it does not remove installed versions without an explicit security policy.

## Source loader

`.dlabs/php-source-loader/` can produce protected PHP inside an artifact; `PackageRelease` still signs the final ZIP hash. It replaces neither the supply-chain signature nor decrypt-key delivery, and must never hold one global decrypt key handed out on a client-side license boolean. Integration is locked (`.dlabs/php-source-loader/docs/90-roadmap-locked.md`).

## Failure and idempotency

- Same blob hash: reuse cache. Resending `PackageRelease`/`LicenseBundle`/blob is idempotent by hash/id.
- License delivered, artifact failed: state in `fulfillment_json`; license not reissued. Artifact delivered, bundle failed: package stays inert/gated.
- Install crash: staging rolls back; license/event unchanged.
