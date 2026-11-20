# Licensing engine (`app/Licensing/`)

Entry point: core vs package split, module map, contracts, core gate, default parameters, pitfalls.

| Doc | Covers |
|---|---|
| [`10-trust-chain.md`](10-trust-chain.md) | Root council, `RootPolicy`, certs, capabilities |
| [`11-key-protection.md`](11-key-protection.md) | `KeyEnvelope`, passphrase, backup, root ceremony |
| [`12-threat-model.md`](12-threat-model.md) | Threat matrix, fail-closed table |
| [`20-license-chain.md`](20-license-chain.md) | Per-issuer forest, payload, event, sequence |
| [`21-replication-and-verification.md`](21-replication-and-verification.md) | `LicenseStore`, forks, authority events, ingest |
| [`22-reseller-delegation.md`](22-reseller-delegation.md) | Quota, top-up, cascade revoke |
| [`23-license-lifecycle.md`](23-license-lifecycle.md) | Issue/renew/revoke/migrate, idempotency, fold |
| [`30-delivery-and-runtime.md`](30-delivery-and-runtime.md) | `PackageRelease`, delivery, install |
| [`31-runtime-enforcement.md`](31-runtime-enforcement.md) | `ctx.license`, gating, trial, clock, revocation |
| [`40-invariants.md`](40-invariants.md) | Hard invariants |
| [`50-end-to-end-flow.md`](50-end-to-end-flow.md) | Purchase flow, ceremony orchestration, KeyVault |

## What stays in core

`app/Licensing/` holds the **gate** (verification + enforcement), not the whole machine. `ctx.license` gates every package including core activation (product `dlabsos-core`); if the gate lived in a package, core could not activate when that package is missing/corrupt. A node without the storefront still verifies its own licenses. Not in core: `Catalog/`, `Package/`, all issuance.

Dependency is one-way, guarded by `tests/Unit/Licensing/LicenseLifecycleTest.php` (rejects `App\Plugins\*` in `app/Licensing/`, even in comments):

```
packages (DMarket, DMarketIssuance, ...) --uses--> app/Licensing
app/Licensing --NEVER--> App\Plugins\*
```

Core notifies packages by **events**: `CertRevoked` (catalog/package artifacts vanish) and `AuthorityEventStored` (waiting artifacts leave quarantine); `DMarket` listeners react. `PinnedBlobRegistry` uses the same pattern. Licensing touches no Rust ([`../50-workspace/70-p2p/README.md`](../50-workspace/70-p2p/README.md)).

## Layers

| Layer | Location | Contents | Shipped to |
|---|---|---|---|
| Verification | `app/Licensing/` | canonical, cert, governance, fold, verifier, store, runtime gate | every node |
| Key custody | `app/KeyVault/` | `HotKeyVault`, `KeyEnvelope`, `MachineId`, `UnlocksRoleKey`/`UnlocksKey` | every node (buyers sign their own orders; licensing, listing and wallet share one vault) |
| Commerce | `DMarket` (protected) | `Catalog/`, `Package/`, buyer order flow, `VaultPayloads`, UI | every node (license recovery path) |
| Issuance | `DMarketIssuance` (headless, see [`../50-workspace/10-plugins.md`](../50-workspace/10-plugins.md)) | `Issuance/`, root ceremony, catalog/release publication, CLI | issuer machine only |
| Operational faces | `DMarketGovernance`, `DMarketCatalog`, `DMarketOrderApproval`, `DMarketResellerAdmin`, `DMarketReleasePublishing`, `DMarketOps`, `DMarketReseller` | UI, routes, controllers | office/partner machines only |

- Buyer and issuer sides are separate **classes**: `LicenseOrderInbox` (receives) vs `LicenseOrderApproval` (issues). Receiving needs no key, cert or ceremony; one shared class would force the App Store shipped to buyers to require an issuance class never installed there.
- The buyer stores private payloads: `VaultPayloads` + `license_bundle_vault` belong to `DMarket`. Core owns only the contract `PayloadVault` with default `NoPayloadVault`. An empty vault shifts toward safe: renew/migrate unreadable, so a license looks expired sooner, never alive longer.

## Module map (`app/Licensing/`)

- **Foundation:** `Canonical` (canonical encoding, sha256, ed25519 via `ext-sodium`, 32-byte seed compatible with `iroh::SecretKey`), `DomainSeparation` (tag `DLABSOS-DMARKET-V1\0`, `network_id`, canonical `object_type` list incl. 4 order objects), `SignedStruct`, `Capability` (closed enum).
- **`Cert/`:** `RootPolicy`, `RootRotation`, `OperationalSignerCert`, `ResellerCert`, `ReleaseSignerCert`, `ProductScope`, `SignerEndpointBinding`.
- **`Governance/`:** `AuthorityEvent`, `QuotaTopup`, `CascadeRevoke`.
- **`License/`:** `LicensePayload` (private), `IssuerEvent` (public), `LicenseBundle`, `LicenseFold`, `Entitlement`/`EntitlementState` (`active`/`expired`/`revoked`/`quarantined`/`absent`), `PayloadVault` (implementation in `dmarket-licensing-kit`).
- **`Verifier/`:** `ChainVerifier`, `ForkDetector`, `QuotaVerifier`.
- **`Store/`:** `LicenseTopic`, `LicenseIngestPipeline`/`AuthorityIngestPipeline`, `CertResolver` (`isRevoked()`/`revokedCertIds()` single source), `RootPolicyStore`/`RootPolicyResolver`/`StaticRootPolicyResolver`, `EntitlementRefresher`, `LicenseStore` (`tipFor()`, `entitlementFor()`, `forkedIssuers()`, `reprocessQuarantine()`, `statusSummary()`), `EntitlementCacheUpdater`, `CheckpointBuilder`, `WireCodec`.
- **`Runtime/`:** `LicenseService`, `LicenseDecision`, `LicenseFreshness`, `GateReadiness`/`GateSnapshot`, `Trial/*`.

Catalog/package verification is `DMarket`'s ([`plugins/DMarket/docs/32-market-catalog-and-discovery.md`](../../../plugins/DMarket/docs/32-market-catalog-and-discovery.md), [`plugins/DMarket/docs/40-package-delivery.md`](../../../plugins/DMarket/docs/40-package-delivery.md)).

Tables. Core: `license_{issuer_events,authority_events,checkpoints,entitlement_cache,trials,gate_snapshots}`, `dmarket_orders` (owned by `App\Commerce`). `DMarket`: `dmarket_catalog_{products,offers}`, `dmarket_package_{releases,withdrawals}`, `license_bundle_vault`. `DMarketIssuance`: `license_approval_journal`.

## Contracts used from outside

### `LicenseService` (PHP)

```php
$license->status($productId);                           // read only
$license->require($productId, ['allow_trial' => true]); // may START a trial
```

Returns `LicenseDecision` (`productId`, `status`, `allowed`, `licenseId`, `effectiveExpiry`, `reasonCode`, `trial`). `allowed` only when entitlement is `active`, or a trial is alive and the caller allows it.

- Derived purely from the local `EntitlementCacheRecord` + local trial row. Freshness is not guaranteed; it is reported separately (`LicenseFreshness`: `stale` after 86400 s without sync, `forked`) and on the buyer side is an indicator, not a gate.
- An entitlement in **any** state closes the trial path (else a just-revoked license would hand out a fresh trial).

### Middleware `RequireLicense`

Alias `'license'`: `->middleware('license:{product_id}')`. Fail-closed: anything but `allowed` is 403 `{error: 'license_required', ...decision}`. Not yet applied to any production route; locked by tests via a test-only route.

### `ctx.license` (frontend)

`resources/js/kernel/license/client.js` (module-level cache, fetch-on-demand):

- `status(productId)` -> `GET /api/licenses/decision/{product_id}`; `require(productId)` -> `POST .../require` (state-changing).
- `refresh(productId)` invalidates cache + notifies.
- `onChange(productId, cb)`: server broadcasts `EntitlementChanged` (`ShouldBroadcastNow`, public channel `licenses`). Without Echo (no `reverb:start`) it is silent; manual refresh works. The decision stays server-side.

### Endpoints

| Route | Nature |
|---|---|
| `GET /api/licenses/status` | forest summary + `core_gate` + `recovery_surfaces` + `freshness`. **Writes** one observation row per day (`GateReadiness::snapshotToday()`). |
| `GET /api/licenses/entitlements/{product_id}` | raw `EntitlementCacheRecord`, debug. |
| `GET /api/licenses/decision/{product_id}` | `LicenseDecision`; advances trial clock high-water mark, never starts a trial. |
| `POST /api/licenses/decision/{product_id}/require` | the gate; may start a trial. Needs `X-Requested-With: XMLHttpRequest` and passes `browser.origin` (`VerifyBrowserOrigin`, [`../00-architecture.md`](../00-architecture.md)). |
| `GET /api/licenses/events` | stored event introspection. |

No `/api/licenses/*` endpoint is truly side-effect-free.

### Loader gating

Mount points check the manifest before loading a bundle: `Window.svelte` (plugin/widget `window`) and `WidgetHost.svelte::surface()` (`rail`/`overlay`).

```json
"license": { "product_id": "dlabsos-dkit", "required": true, "trial": { "days": 30 } }
```

**Fail-open:** no `license` or no `required: true` is never gated. `widgetLoader.js::listWidgetSurfaces()` and `pluginRegistry.js` pass the field through (`null` if absent). A closed gate mounts `LicenseGate.svelte` imperatively **replacing** the plugin/widget body, so the premium bundle never lazy-loads. `trial.days` decides nothing ([`31-runtime-enforcement.md`](31-runtime-enforcement.md#trial)).

## Core gate (`core_gate`)

`config/licensing.core_gate` is **`false` (fail-open) on personal/developer installs, deliberately**: arming it starts a real 30-day trial clock on an install without entitlement and is the one switch that can lock the owner out of their own desktop. The mechanism is complete and tested:

- `dlabsos-core` has 30 days in `config/licensing.trial_days`; without it `default` 0 closes the gate on the first request. Guarded by `tests/Feature/Licensing/Runtime/CoreTrialConfigTest.php` against the REAL config.
- The clock starts the day the gate is armed: `Window.svelte`/`WidgetHost.svelte` call `license.require(CORE)` only after the server's `isCoreGateArmed()` is `true`.
- `recovery_surfaces` (`config/licensing.php`, via `/api/licenses/status`) stay open without a core license; it is "what you need to get out", not a "free" list: `dmarket*` (buy/activate), `dsystem` (diagnose), `dchat` (mesh sync), widget `metrics`. Server-side so `GateReadiness` uses the same list.
- `core_gate: true` without a recovery list means "do not gate". Guarded by `restricted-shell.test.js`.
- Gated rail/overlay surfaces are hidden (`surfacesBlockedByCoreGate()`); WINDOW surfaces show `LicenseGate`. Silent server = full desktop.
- `GateReadiness::simulate()` computes which surfaces WOULD close; `snapshotToday()` writes one row/day to `license_gate_snapshots` (`observed_on` unique) from `LicensingController::status()` (no scheduler). It uses `status()`, which never starts a trial. "Day" follows `app.timezone` (UTC): 07:00 on a WIB machine. Installed packages come via `App\Contracts\InstalledSurfaces` + `App\Support\ManifestInstalledSurfaces` (`app/Licensing` has zero dependency on `App\Plugins\*`).

Gate active today: **DKit** (`dlabsos-dkit`, 30-day trial), a component gallery, so a wrong gate closes one window.

## Default parameters (v1)

| Parameter | Default |
|---|---|
| Root council threshold | 2-of-3 (three separate physical key holders). |
| Operational signer cert validity | 12 months. |
| Reseller cert validity | at most 12 months. |
| Issuer status freshness | governance sync <= 24 h required to issue, renew or revoke licenses. |
| Maximum subscription term | 365 days per term. |
| License renewal horizon | at most 400 days from renew time. |
| Device-migration cooldown | 24 h (at most 3 times in 90 days). |
| Clock-rollback tolerance | at most 5 minutes before the status is marked suspicious. |
| Hot-key idle lock | 15 minutes. |
| Argon2id KDF | 64 MiB memory, 3 iterations, parallelism 1 (target 250-750 ms). |

## Known limits and pitfalls

- **Private `LicensePayload` never crosses the public feed.** `EntitlementCacheUpdater` takes `$payloadsByCommitment` explicitly from the caller; revocation is the exception ([`31-runtime-enforcement.md`](31-runtime-enforcement.md#revocation-enforced-from-the-public-feed)).
- **Release path is separate.** `CertResolver::resolve()` never returns `ReleaseSignerCert`; release consumers use `resolveReleaseSigner()`. Locked by `ReleaseSignerSeparationTest`.
- **Revocation applies in two layers.** A sweep on store (`AuthorityIngestPipeline` emits `CertRevoked` -> `PurgeRevokedCertArtifacts` deletes that cert's products/offers/releases; deleted so the final state equals revoke-arrived-first) AND a read-time gate (`MarketStore::verified*()`/`PackageStore::verified*()` filter `revokedCertIds()`, uncached). Emitted from the pipeline: the one point every revoke path crosses.
- **`PackageWithdrawal` is deliberately not swept.** `verifyWithdrawal()` does not require the release's own cert, so deleting a revoked cert's withdrawals could resurrect a withdrawn release (fail-open).
- **No auto-expire of orders** (no scheduler; on a single-user desktop expiry would depend on the machine being awake). The seller expires (`OrderService::expire()`, notice `order-status`), and expiry **before `payment_deadline` is refused**.
- **`config/licensing.root_policy.root_keys` is empty by default** = no root, root-authored ingest fail-closed. The real policy is DB-backed (`Setting licensing_root_policy` via `RootPolicyStore`); config is fallback, may come from env `LICENSING_ROOT_KEYS` (JSON `{key_id,pubkey}` array), parsed **leniently** (broken JSON -> `[]`).
- **`allow_insecure_ui_bootstrap` stays `false` in `.env`.** `POST /root/bootstrap` generates a root private key in the server process: a UX prototype, not a production pattern.
- **A new buyer node needs the genesis `RootPolicy`** to verify any cert: `php artisan license:root-policy:seed` (`--file=` JSON, or env `LICENSING_ROOT_KEYS`; `--force`, `--dry-run`). Only public keys + threshold. Idempotent; **refuses to overwrite** a stored policy without `--force`; checks 64-hex pubkeys, threshold range, unique pubkeys; **exits 0 when no genesis** because `entrypoint.sh` runs it every boot under `set -e`.

## Not built yet

- Arming `core_gate` + `RequireLicense` on production routes. The restricted-shell browser test is not run: arming starts a real 30-day clock on this machine; the owner decides.
- Reseller -> admin top-up request protocol (no mailbox app; "Minta Top-up" button removed). Likewise "Rotasi Endpoint" (a binding has no forest of its own) and "Tandai Masalah Bayar" (no seller-triggered transition in `OrderStateMachine`).
- Keychain/Secure Enclave/TPM/FIDO2 and operator key distribution via mailbox: [`11-key-protection.md`](11-key-protection.md).

## Tests

`tests/Unit/Licensing/`, `tests/Feature/Licensing/`, `plugins/DMarketIssuance/Tests/`, `resources/js/__tests__/restricted-shell.test.js`; golden vectors in `tests/Fixtures/licensing/golden-vectors.json`.
