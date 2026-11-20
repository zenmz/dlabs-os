# Package Delivery — Modules, Byte Path, Transfer Direction

Modules that move package bytes, and why the buyer pulls. Read before touching `Package/`, `ArtifactFetcher`, or `FetchPurchasedArtifactJob`. Core guarantees entitlement ([`docs/00-reference/60-licensing/`](../../../docs/00-reference/60-licensing/README.md)); this moves bytes; an artifact without entitlement stays inert.

## Modules

- **`Catalog/` — what is sold:** `ProductDefinition`, `VendorOffer`, `CatalogVerifier`, `CatalogIngestPipeline`, `MarketStore`, `CatalogTopic`, `CatalogWireCodec` — see [`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md).
- **`Package/` — the bytes:** `PackageRelease` (`artifact_format`, `platform`, `compatibility`, `manifest_hash`, `source_protection`), `PackageWithdrawal`, `PackageVerifier`, `PackageIngestPipeline`, `PackageStore` (`installableReleases()` filters withdrawn + platform mismatch), `ArtifactFetcher`/`ArtifactVerifier`/`ArtifactInspector`, `MirrorDirectory`, `PackageDeliveryService`, `PackageInstaller`.

## Byte path

Uses the kernel blob store as-is, no Rust changes:

| Part | Class | Notes |
|---|---|---|
| Kernel wrapper | `P2pService::blobSend/blobPull/blobHas/blobPath` | `POST /blobs`, `POST /blobs/pull`; `config('p2p.blob_dir')` is the only place PHP knows the blob store layout |
| Publisher provides bytes | `ArtifactStore::materializeToBlobStore()` | hardlinks into the daemon blob store **before** broadcasting metadata; `ArtifactStore` stays the source of truth (`daemon:sync --purge` can wipe the blob store) |
| Byte facts | `App\Plugins\DMarket\Package\ArtifactInspector` | shared by publisher AND receiver so `artifact_hash`/`manifest_hash` never differ by reader |
| Byte verification | `App\Plugins\DMarket\Package\ArtifactVerifier` | hash, size, manifest_hash, product_id, platform, min/max kernel, withdrawn |
| Fetching | `App\Plugins\DMarket\Package\ArtifactFetcher` | local → explicit peer → mirror; a bad manual file **stops**, never silently falls back to the network |
| Mirror | `App\Plugins\DMarket\Package\MirrorDirectory` | CRDT doc `dlabsos-dmarket-mirror-v1`, key `artifact:{hash}:{endpoint}` (kernel doc is flat LWW; a key without endpoint would overwrite) |
| Install | `App\Support\PackageInstaller` + `PluginPackager::import()` | in `Support/`, not `Licensing/`: core licensing must run without plugin code loaded |
| CLI | `package:fetch`, `package:install`, `package:mirror` | |

Kernel limits: **64 MB** per artifact (`MAX_BLOB`), **no resume** — an interrupted transfer restarts from zero.

## Transfer direction: buyer pulls, seller does not push

Why: `ArtifactFetcher` has ordered sources (local → seller peer → mirror) with uniform verification; the buyer is the one who retries (offline at approval, a push buyer can only wait); push loads up to 64 MB per order into seller memory. `blobSend()` stays unused for artifacts.

| Part | Class | Notes |
|---|---|---|
| Trigger | `DMarketOrderMailboxListener::onApproved()` | after `ingestApproved()`, **dispatches a job** — bytes are never pulled inside the listener, which lives on the `p2p:listen` SSE connection |
| Job | `App\Jobs\FetchPurchasedArtifactJob` | `database` queue; idempotent (local bytes that pass verification are not re-pulled) |
| Selector + recorder | `App\Plugins\DMarket\Package\PackageDeliveryService` | picks the latest installable release, pulls from the seller endpoint, records the result |
| Delivery record | `App\Plugins\DMarket\Package\PackageDelivery` | stored in `dmarket_orders.fulfillment_json` key `package` |
| Buyer UI | `DMarketPackageController` + `plugins/DMarket/frontend/components/packages/` | list per active entitlement, verification panel, install + queue rebuild |

- Order status does not grow (no `license_delivered`/`package_pending`): the order is done once the license is delivered; byte state lives in `fulfillment_json`.
- No pause/cancel or percent progress: no resume and `POST /blobs/pull` is one blocking call. UI shows `waiting for bytes / bytes ready / rejected` + sources tried.
