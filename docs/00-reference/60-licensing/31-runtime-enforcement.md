# Runtime enforcement: `ctx.license`, gating, trial, clock, revocation

How a license decision reaches UI and backend (`app/Licensing/Runtime/`, loader gates). HTTP/PHP contracts and endpoints: [`README.md`](README.md#contracts-used-from-outside).

## Verifier

Runtime verification is a pure-PHP verifier (`App\Licensing\Runtime\*`) enforced by middleware `RequireLicense`. It keeps the Rust P2P kernel free of licensing logic, protects backend routes from frontend bypass, and avoids JS/PHP/Rust drift. Frontend and backend consume only the decision + evidence summary.

Decision: `product_id`, `status` (`active|expired|revoked|missing|stale|quarantined|forked`), `kind`, `license_id`, `bound_node_pubkey`, `effective_expiry`, `issuer`, `verified_at`, `last_mesh_sync_at`, `reason_code`.

## `ctx.license` and manifest

```js
ctx.license.status(productId)
ctx.license.require(productId, { allowTrial: true })
ctx.license.onChange(productId, callback)
ctx.license.openMarket(productId)
```

`require()` returns a decision object (not a boolean) so the UI can explain expired/revoked/offline/stale.

```json
{ "slug": "example",
  "license": { "product_id": "plugin:example", "required": true, "trial": { "days": 14 } } }
```

Widgets use the same field in `widgets/{Nama}/frontend/manifest.json`. Optional; no `license` = free. `product_id` must match the signed ProductDefinition; packager/tests reject duplicates. `trial.days` is informational ([Trial](#trial)).

## Gating

- **Loader:** before `loadPlugin()`/`loadWidget()` imports a premium bundle, query local entitlement: active/trial mounts; otherwise mount core-owned `LicenseGate` instead of the plugin source, with a button opening DMarket at that product. Not the only gate.
- **Backend:** premium routes/actions that mutate data or run daemons must use `RequireLicense("plugin:{slug}")`. `LicenseService` reads the local `LicenseStore` with a short cache; unknown status fails closed for premium actions while health/recovery/DMarket routes stay open. Plugin code may check entitlement for feature tiers, but the middleware is the authoritative boundary.
- **WASM backends:** the `licensing.get-status(package-slug)` hostcall resolves the slug's manifest `license` block and returns `LicenseService::status()` for its `product_id` (`valid` = `allowed`, `tier` = decision status, `expires-at` = RFC 3339 effective expiry); it never starts a trial. No `license`/`product_id` = `valid: true, tier: "free"`; `required` without `product_id`, a missing resolver, or a store error = `valid: false, tier: "absent"`.

## Core license and restricted shell

An expired/absent core license puts the desktop into **restricted shell**: recovery paths and user data are never deleted, so users can renew or back up.

- Stay available: DMarket, DSystem license settings, P2P sync, bundle import, backup/restore, diagnostics (`recovery_surfaces`, [`README.md`](README.md#core-gate-core_gate)).
- Premium plugins/widgets stay locked unless they hold their own entitlement (default: core entitlement also required). After trial only premium operations lock.

## Trial

- `dlabsos-core` gets 30 days (`config/licensing.trial_days`); other packages 0-30 days from the same config. `default` 0 = no trial (fail-closed); max 30 enforced by `TrialService`.
- Manifest `trial.days` decides nothing: the manifest ships inside the user-installed package, so it could grant itself an endless trial.
- Records are MAC'd with machine-id (not a hot-key signature) so any request can evaluate them without a passphrase. The MAC covers all deciding fields including the clock high-water mark: a row copied from another machine becomes `trial-tampered`.
- A verifier error never starts a trial. An entitlement in any state closes the trial path.
- Reinstall / new node identity may reset a trial: accepted v1 soft-DRM limit. No `monotonic_elapsed_checkpoint` (PHP's monotonic clock lives for one request).

## Clock handling

No central time server; the verifier uses the local UTC clock, the max valid `issued_at` ever seen, and the stored `last_seen_wall_clock`. A **high-water mark** is kept and operations are refused when the clock moves back beyond **5 minutes**: status `clock-suspicious` (for trials an indicator, status stays `trial`). Deterrence/diagnostics, not trusted time.

## Cache and offline

- Verified bundles are stored locally; no online vendor needed. A previously verified lifetime license runs offline with a freshness indicator (revocation is eventual); a subscription runs until its local effective expiry.
- `last_mesh_sync_at` is shown in the UI; `LicenseFreshness` reports `stale` after 86400 s and `forked` (buyer side: indicator, not gate).
- Privileged issuance needs governance freshness <= 24 h with no fork/gap; buyer runtime does not.

## Revocation enforced from the public feed

Revocation is verified straight from the public feed event, and the entitlement cache is recomputed on every sync path (`EntitlementRefresher`, called by `LicenseFeedIngestListener` and `license:catch-up`), so it does not depend on the seller re-sending a private bundle.

A public `IssuerEvent` with `action=revoke` carries `replaces_commitment` pointing at the payload the buyer holds and already passed `ChainVerifier`; only `reason_code` lives solely in the private payload. The random per-payload `commitment_salt` keeps privacy: only the holder can link the revoke to its license.

Rules (`tests/Unit/Licensing/PublicRevocationFoldTest.php`, `tests/Feature/Licensing/RevocationClosesGateFromFeedTest.php`):

- **Only `revoke` is read from entries without payload.** A renew without payload advances chain position but not license terms; `renew`/`migrate` need the validated private payload.
- **The public chain is walked through events whose payload this node does not own**, so a revoke behind a renew whose bundle never arrived still links; the backward walk stops only on a commitment present in the vault.
- **Revoking someone else's license on the same feed does not touch this node's**; isolation comes from the salted commitment, not `license_id` filtering.

A feed-only revoke uses `reason_code` `revoked-feed-only`; the real reason overrides it when the payload arrives.
