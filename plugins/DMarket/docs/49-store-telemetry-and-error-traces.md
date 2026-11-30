# Store Telemetry and Error Traces (plan)

Mandatory, traceable lifecycle and crash reporting from buyer nodes to the publishing store, giving developers a Play Store / App Store-style health console. Planned, not implemented.

**Port status (Rust):** `src/telemetry.rs` with `/telemetry/*`, `/ratings*` and the `dmarket-telemetry` mailbox; the Developer Console screen is S4.8.

## 1. Traceability invariant

- **Mandatory (no opt-out):** DLabsOS and DMarket are traceable by design. Buyer nodes MUST emit `InstallReport` on package install/update/uninstall/failure and `ErrorReport` on unhandled plugin/widget errors to the owning store.
- **Store-scoped, not public:** Reports travel over encrypted P2P mailbox (`ctx.p2p.mailbox("dmarket-telemetry")`) directly to the store's `endpoint_id` (from `StoreProfile` / `VendorOffer`). They MUST NOT enter the public `MarketStore` or `LicenseStore`.
- **Privacy boundary:** Traceability covers package health and installation state, never user business data, files, or credentials. All traces MUST pass the buyer-side sanitizer before leaving the node.

## 2. Wire objects

### `InstallReport`

Emitted automatically after `LicenseBundle` + `PackageRelease` processing:

```text
InstallReport {
  schema_version,
  report_id,
  order_id | null,              // links to the OrderRequest that triggered the install
  store_pubkey,
  product_id,
  version,
  status: "installed" | "install_failed" | "updated" | "uninstalled",
  os,                           // e.g. "darwin" | "linux" | "windows"
  dlabsos_version,
  error_code | null,            // e.g. "hash_mismatch" | "missing_dependency" | "permission_denied"
  error_detail | null,          // sanitized failure summary
  reported_at,
  buyer_node_pubkey,
  signature_by_buyer_node
}
```

- When `status = "installed"` or `"updated"` for an order, `InstallReport` also serves as the terminal `Delivered` confirmation for that order ([`35-order-protocol.md`](35-order-protocol.md)).

### `ErrorReport`

Emitted when an installed plugin or widget raises an unhandled PHP or frontend JS exception:

```text
ErrorReport {
  schema_version,
  report_id,
  store_pubkey,
  product_id,
  version,
  runtime: "php" | "js",
  error_class,                  // e.g. "TypeError" | "RuntimeException"
  message,                      // sanitized message
  sanitized_stack_trace,        // array of frames, max 30 frames
  fingerprint,                  // sha256(product_id || runtime || error_class || top_frames)
  occurred_at,
  buyer_node_pubkey,
  signature_by_buyer_node
}
```

## 3. Sanitization rules (MUST)

Before `InstallReport.error_detail` or `ErrorReport` leaves the buyer node:

1. **Path normalization:** Strip OS user home prefixes (`/Users/<name>/`, `/home/<name>/`, `C:\Users\<name>\`) to `<home>/` and workspace roots to `<workspace>/`.
2. **Secret scrubbing:** Redact bearer tokens, API keys, `.env` values, passphrases, PINs, and `KeyVault` envelope strings.
3. **Frame & size cap:** Truncate `sanitized_stack_trace` to 30 frames and `message` to 1 KB so payloads stay well under the 400 KB mailbox cap.

## 4. Store Developer Console (`My store > Telemetry`)

The store node stores incoming reports in its local-only DB and aggregates:

- **Install & Version Adoption:** Active installs, version distribution, OS breakdown, install success vs failure rate.
- **Crash & Error Vitals:** Errors grouped by `(product_id, version, fingerprint)` showing occurrence count, affected device count (`distinct buyer_node_pubkey`), first/last seen, and sanitized stack trace.
- **Ingest Guard:** The store deduplicates/rate-limits identical `(buyer_node_pubkey, fingerprint)` bursts (e.g., max 1 per 5 minutes per device) and drops reports for `product_id`s not owned by this store.
