# End-to-end flow, root ceremony orchestration, KeyVault

Purchase flow across packages, ceremony orchestration, `app/KeyVault/` implementation. Crypto rules: [`11-key-protection.md`](11-key-protection.md).

## Flow

```
root ceremony -> OperationalSignerCert / ResellerCert / ReleaseSignerCert
      `-> ProductDefinition + VendorOffer + PackageRelease -(CatalogTopic feed)-> buyer
buyer:  OrderRequest -> OrderAccepted -> PaymentReported -> OrderApproved
        (free offer, amount_minor = 0: OrderRequest -> OrderApproved)
        (mailbox app=dmarket-order, ECDH X25519 + ed25519)
seller: approve() -> LicenseIssuanceService::issue()
        -> LicenseBundle -(mailbox app=dmarket-license)-> LicenseBundleImporter
buyer:  EntitlementCacheRecord(state=active) -> ctx.license / RequireLicense
        FetchPurchasedArtifactJob -> artifact bytes
```

- **Catalog.** `CatalogPublishService` (kit) or `DMarketCatalog`/`DMarketReseller` UI publish over `CatalogTopic`. Releases share the **same topic** with a different kind (`PackageWireCodec`), so no second subscription; `CatalogFeedIngestListener` handles both.
- **Order.** Shared protocol in core `App\Commerce\Order\*`: 4 wire objects + `OrderStatus`/`OrderStateMachine`/`OrderTopic`/`OrderRecord`/`OrderService` + `OrderMessenger` (the single "known contact" gate) + `OrderRecords`. License-only parts stay in the kit (`OrderApproved`, `LicenseOrderService`). `OrderStateMachine` is chosen per `dmarket_orders.vertical` (`license` default; `marketplace` has no transition to `approved`); `App\Commerce\SigningKey` abstracts the key so core does not depend on the kit. `dmarket_orders` is **local-only per party**, PK `(order_id, role)`. The buyer signs `OrderRequest` with KeyVault role `buyer`; the P2P node key lives in the Rust daemon, which has no arbitrary-sign API.
- **Issuance.** `approve()` calls `LicenseIssuanceService::issue()` (`orderRefHash` = `order_id`). Idempotent in two layers: the `OrderService` guard (already `approved`/`delivered` returns existing) and the write-ahead `license_approval_journal` (full payload **before** signing, so a post-crash retry yields an identical `event_hash` and the second ingest is `Duplicate`). The issuer persists its own payload to `license_bundle_vault` on each ingest-passing event; without it `renew()`/`revoke()`/`migrate()` cannot run and `migrate()` always fails "chain broken".
- **Bundle delivery.** `LicenseBundleAssembler` -> `LicenseBundleMailboxSender` (app `dmarket-license`). Mailbox `id` = `event_hash` of the main IssuerEvent, **not** `license_id` (each issue/renew/revoke/migrate is a new id; [`../50-workspace/70-p2p/40-mailbox.md`](../50-workspace/70-p2p/40-mailbox.md)). The recipient must already be a CRDT contact (`enc_pubkey` set), checked explicitly, never auto-added. `LicenseBundleImporter` is **100% offline** (never touches `P2pService`). No auto-send after `license:issue`; `license:bundle:send` is operator-triggered.
- **Event intake.** Two paths into one pipeline (dedupe by hash): SSE listeners via `php artisan p2p:listen` (`LicenseFeedIngestListener`, `CatalogFeedIngestListener`, `LicenseBundleMailboxListener`, `DMarketOrderMailboxListener`) and `license:catch-up`/`catalog:catch-up`. An invalid frame is logged and skipped, never thrown, so it cannot drop the SSE connection.
- **Artifact bytes.** The buyer **pulls**: `DMarketOrderMailboxListener` queues `FetchPurchasedArtifactJob` after `order-approved` (a job, since the listener lives inside an SSE connection that must not be held for tens of seconds). Rules: [`30-delivery-and-runtime.md`](30-delivery-and-runtime.md).

## Root ceremony orchestration

The root private key never enters the browser or a server process. `DMarketGovernance/Http/Controllers/RootCeremonyController.php` wraps the same kit service the CLI uses:

1. `governance:root:draft` builds the struct.
2. `governance:root:sign-share {request-id} {holder}` runs **in a terminal** per holder -> JSON `{key_id, signature}`.
3. Import via endpoint `storeSignature` or `governance:root:aggregate-publish`; `RootCeremonyAggregator` produces `root_signatures` for `RootPolicy::verifyThresholdSignatures()`.

Operational certs go through the two-phase `DMarketOps` queue: **"Ajukan"** (prepare requester key + `dmarket_ops_signing_requests` row, no root touch) and **"Antrean"** (review + issue; root council signs). Requests come from that plugin's form (mode `passphrase`) or from the key-owning plugin via `SigningRequestQueue` (mode `holder_pubkey`), not internal HTTP. The 9-step ceremony is `CertIssuanceCeremony::issue()`; per-type field validation `Issuance\CertFieldSpec`; type -> vault `KeyVault\Support\CertVaultRole`.

## KeyVault (`app/KeyVault/`)

Core-owned so every feature (transaction signing, listing, license) shares one vault; ships to **every** node. `ext-sodium` (Argon2id, AEAD `xchacha20poly1305_ietf`), no new Composer dependency.

- `HotKeyVault`: generate/unlock/rewrap + idle lock (15 min) + backoff after 5 failures; private keys only in memory (`UnlockedKey`).
- Ten signing commands (`license:issue/renew/revoke/migrate`, `order:accept/approve`, `catalog:publish-product/offer`, `reseller:topup/cascade-revoke`) use `UnlocksKey::unlockSigningKey()`: an operator `--role` is honored as escape hatch, else the location derives from the cert.
- **Flat** roles stay correct as is: `buyer`/`merchant` (`order:submit`, `order:report-payment`, `market:*`, `listing:*`).
- Machine ID adapters: [`11-key-protection.md`](11-key-protection.md#kdf-and-machine-id).
